// Shared DOM helpers for resizable/wrapping tables: colgroups, handles and hover tooltips.

import { MAX_COL_WIDTH, MIN_COL_WIDTH, hasFixedWidths, isColumnWidth, normalizeColumnWidths, totalWidth } from "@/viewers/tableWidths.js";

export const COL_RESIZE_CLASS = "col-resize";

const hoveredTitles = new WeakMap();
const activeHoverCells = new Set();

function cellSpan(cell) {
  const raw = cell.getAttribute?.("colspan");
  const span = Number(raw ?? cell.colSpan ?? 1);
  return Number.isInteger(span) && span > 0 ? span : 1;
}

function ownCellsOf(row) {
  return [...(row?.children ?? [])].filter((cell) => cell.tagName === "TH" || cell.tagName === "TD");
}

/** Rows owned by the table, excluding rows inside nested tables. */
export function ownRowsOf(table) {
  const rows = [];
  for (const child of table?.children ?? []) {
    if (child.tagName === "TR") rows.push(child);
    else if (child.tagName === "THEAD" || child.tagName === "TBODY" || child.tagName === "TFOOT") {
      for (const row of child.children ?? []) if (row.tagName === "TR") rows.push(row);
    }
  }
  return rows;
}

export function headerRowOf(table) {
  const rows = ownRowsOf(table);
  return rows.find((row) => row.parentElement?.tagName === "THEAD") ?? rows[0] ?? null;
}

export function headerCellsOf(table) {
  return ownCellsOf(headerRowOf(table));
}

function headerEntriesOf(table) {
  const entries = [];
  let col = 0;
  for (const cell of headerCellsOf(table)) {
    const span = cellSpan(cell);
    entries.push({ cell, col, span, lastCol: col + span - 1 });
    col += span;
  }
  return entries;
}

/** Number of columns in the table's own rows, honoring colspan and ignoring nested tables. */
export function tableColumnCount(table) {
  let count = 0;
  for (const row of ownRowsOf(table)) {
    const cols = ownCellsOf(row).reduce((sum, cell) => sum + cellSpan(cell), 0);
    count = Math.max(count, cols);
  }
  return count;
}

function measuredCellWidth(cell) {
  const rect = cell.getBoundingClientRect?.();
  const rendered = rect && Number.isFinite(rect.width) ? rect.width : 0;
  if (rendered > 0) return Math.max(MIN_COL_WIDTH, Math.round(rendered));
  const styled = parseFloat(cell.style?.width || "");
  return Number.isFinite(styled) && styled > 0 ? Math.max(MIN_COL_WIDTH, Math.round(styled)) : MIN_COL_WIDTH;
}

export const TABLE_MEASURE_CLASS = "table-measure-clone";

/** Clones a table off-screen in the same container to measure natural widths with its real styles. */
export function prepareTableMeasureClone(table, container = table?.parentElement) {
  if (!table || !container) return null;
  const clone = table.cloneNode(true);
  for (const handle of clone.querySelectorAll(`.${COL_RESIZE_CLASS}`)) handle.remove();
  for (const colgroup of [...(clone.children ?? [])]) {
    if (colgroup.tagName === "COLGROUP") colgroup.remove();
  }
  clone.classList.remove("table-resized", "cells-truncate", "cells-wrap");
  clone.classList.add(TABLE_MEASURE_CLASS);
  clone.removeAttribute("id");
  Object.assign(clone.style, {
    position: "absolute",
    visibility: "hidden",
    left: "-99999px",
    top: "0",
    pointerEvents: "none",
    tableLayout: "auto",
    width: "max-content",
    maxWidth: "none",
    minWidth: "0",
    margin: "0",
  });
  for (const cell of clone.querySelectorAll("th, td")) {
    Object.assign(cell.style, {
      whiteSpace: "nowrap",
      width: "auto",
      maxWidth: "none",
      minWidth: "0",
      overflow: "visible",
      textOverflow: "clip",
    });
  }
  container.appendChild(clone);
  return clone;
}

function measuredCloneWidth(cell) {
  const width = cell.getBoundingClientRect?.().width ?? 0;
  return width > 0 ? Math.ceil(width) + 1 : 0;
}

/** Natural header and content widths per column, used to fit truncated cells without squeezing headers. */
export function measureNaturalColumnWidths(table) {
  const count = Math.max(1, tableColumnCount(table));
  const headers = new Array(count).fill(0);
  const contents = new Array(count).fill(0);
  const clone = prepareTableMeasureClone(table);
  if (!clone) {
    const fallback = () => MIN_COL_WIDTH;
    return { headers: Array.from({ length: count }, fallback), contents: Array.from({ length: count }, fallback) };
  }
  try {
    let headerCol = 0;
    for (const cell of ownCellsOf(headerRowOf(clone))) {
      const span = cellSpan(cell);
      if (span === 1 && headerCol < count) headers[headerCol] = Math.max(headers[headerCol], measuredCloneWidth(cell));
      headerCol += span;
    }
    for (const row of ownRowsOf(clone)) {
      let rowCol = 0;
      for (const cell of ownCellsOf(row)) {
        const span = cellSpan(cell);
        if (span === 1 && rowCol < count) contents[rowCol] = Math.max(contents[rowCol], measuredCloneWidth(cell));
        rowCol += span;
      }
    }
  } finally {
    clone.remove();
  }
  const fallback = (value) => (value > 0 ? value : MIN_COL_WIDTH);
  return { headers: headers.map(fallback), contents: contents.map(fallback) };
}

/** Column index of a cell inside its own row, accounting for colspan. */
export function columnIndexOfCell(cell) {
  const row = cell?.parentElement;
  if (!row) return -1;
  let col = 0;
  for (const sibling of ownCellsOf(row)) {
    if (sibling === cell) return col;
    col += cellSpan(sibling);
  }
  return -1;
}

/** The resize handle of the header cell that covers `col` (its right border). */
export function handleForColumn(table, col) {
  if (!table) return null;
  for (const { cell, col: start, lastCol } of headerEntriesOf(table)) {
    if (col < start || col > lastCol) continue;
    return [...(cell.children ?? [])].find((child) => child.classList?.contains(COL_RESIZE_CLASS)) ?? null;
  }
  return null;
}

export function measureColumnWidths(table) {
  const count = Math.max(1, tableColumnCount(table));
  const out = new Array(count).fill(0);
  const colgroup = [...(table?.children ?? [])].find((child) => child.tagName === "COLGROUP" && child.dataset.capyCols);
  if (colgroup) {
    [...colgroup.children].forEach((col, index) => {
      const width = parseFloat(col.style?.width || "");
      if (index < count && Number.isFinite(width) && width > 0) out[index] = width;
    });
  }
  let col = 0;
  for (const { cell, span } of headerEntriesOf(table)) {
    const width = measuredCellWidth(cell);
    if (span === 1) {
      if (col < count) out[col] = Math.max(out[col], width);
    } else {
      const share = width / span;
      for (let i = 0; i < span && col + i < count; i++) if (!out[col + i]) out[col + i] = share;
    }
    col += span;
  }
  return out.map((width) => (width > 0 ? Math.max(MIN_COL_WIDTH, Math.round(width)) : MIN_COL_WIDTH));
}

function handleWidths(table, widths = null) {
  const cols = Math.max(1, tableColumnCount(table));
  const normalized = normalizeColumnWidths(widths ?? [], cols);
  const measured = measureColumnWidths(table);
  return Array.from({ length: cols }, (_, index) => normalized[index] ?? measured[index] ?? MIN_COL_WIDTH);
}

function syncColumnHandleValues(table, widths = null) {
  const values = handleWidths(table, widths);
  for (const handle of table?.querySelectorAll?.(`.${COL_RESIZE_CLASS}`) ?? []) {
    const col = Number(handle.dataset.col);
    const value = Number.isInteger(col) ? values[col] ?? MIN_COL_WIDTH : MIN_COL_WIDTH;
    handle.setAttribute("aria-orientation", "vertical");
    handle.setAttribute("aria-valuemin", String(MIN_COL_WIDTH));
    handle.setAttribute("aria-valuemax", String(Math.max(MAX_COL_WIDTH, value)));
    handle.setAttribute("aria-valuenow", String(Math.round(value)));
  }
}

/** Adds one focusable resize handle to every header cell, idempotently. */
export function ensureColumnHandles(table, { label = "", doc = table?.ownerDocument } = {}) {
  if (!table || !doc) return;
  for (const { cell, lastCol } of headerEntriesOf(table)) {
    const handles = [...(cell.children ?? [])].filter((child) => child.classList?.contains(COL_RESIZE_CLASS));
    let handle = handles.shift();
    for (const extra of handles) extra.remove();
    if (!handle) {
      handle = doc.createElement("span");
      handle.className = COL_RESIZE_CLASS;
      handle.setAttribute("contenteditable", "false");
      handle.setAttribute("role", "separator");
      handle.setAttribute("tabindex", "0");
      cell.appendChild(handle);
    }
    handle.setAttribute("aria-orientation", "vertical");
    handle.dataset.col = String(lastCol);
    if (label) {
      handle.setAttribute("aria-label", label);
      handle.title = label;
    }
  }
  syncColumnHandleValues(table);
}

/** Converts `colWidths` into fixed-layout `<colgroup>` widths, or removes them when all are automatic. */
export function applyTableColumnWidths(table, rawWidths) {
  if (!table) return;
  const cols = tableColumnCount(table);
  const doc = table.ownerDocument;
  for (const child of [...(table.children ?? [])]) {
    if (child.tagName === "COLGROUP" && child.dataset.capyCols) child.remove();
  }
  const fixed = hasFixedWidths(rawWidths);
  if (!fixed) {
    table.classList.remove("table-resized");
    table.style.tableLayout = "";
    table.style.width = "";
    syncColumnHandleValues(table);
    return;
  }
  const widths = normalizeColumnWidths(rawWidths, cols);
  const colgroup = doc.createElement("colgroup");
  colgroup.dataset.capyCols = "1";
  for (const width of widths) {
    const col = doc.createElement("col");
    if (isColumnWidth(width)) col.style.width = `${width}px`;
    colgroup.appendChild(col);
  }
  table.insertBefore(colgroup, table.firstChild);
  table.classList.add("table-resized");
  table.style.tableLayout = "fixed";
  const allFixed = cols > 0 && widths.every(isColumnWidth);
  table.style.width = allFixed ? `${totalWidth(widths)}px` : "";
  syncColumnHandleValues(table, widths);
}

function restoreHoveredTitle(cell) {
  if (!hoveredTitles.has(cell)) return;
  const original = hoveredTitles.get(cell);
  hoveredTitles.delete(cell);
  activeHoverCells.delete(cell);
  if (original != null) cell.title = original;
  else cell.removeAttribute("title");
}

function pruneDisconnectedHoverCells(keepRoot = null) {
  for (const cell of activeHoverCells) {
    if (cell.isConnected || keepRoot?.contains(cell)) continue;
    hoveredTitles.delete(cell);
    activeHoverCells.delete(cell);
  }
}

/** Restores any transient truncate tooltip inside `root` (undo snapshots, clipboard, mode changes). */
export function clearHoverTooltips(root) {
  pruneDisconnectedHoverCells(root);
  for (const cell of root?.querySelectorAll?.("th, td") ?? []) restoreHoveredTitle(cell);
}

/** Removes the programmatic keyboard focus mark before snapshots/copies so it never gets stuck. */
export function clearResizeFocus(root) {
  for (const handle of root?.querySelectorAll?.(`.${COL_RESIZE_CLASS}.kbd-focus`) ?? []) handle.classList.remove("kbd-focus");
}

/** Serializes `root` without transient focus marks or hover tooltips, leaving the live DOM intact. */
export function snapshotInnerHtml(root) {
  if (!root) return "";
  pruneDisconnectedHoverCells(root);
  const hasFocusMark = Boolean(root.querySelector?.(`.${COL_RESIZE_CLASS}.kbd-focus`));
  let hasHover = false;
  for (const cell of activeHoverCells) {
    if (root.contains(cell)) {
      hasHover = true;
      break;
    }
  }
  if (!hasFocusMark && !hasHover) return root.innerHTML;
  const clone = root.cloneNode(true);
  const liveCells = [...(root.querySelectorAll?.("th, td") ?? [])];
  const cloneCells = [...(clone.querySelectorAll?.("th, td") ?? [])];
  liveCells.forEach((cell, index) => {
    if (!hoveredTitles.has(cell)) return;
    const target = cloneCells[index];
    if (!target) return;
    const original = hoveredTitles.get(cell);
    if (original != null) target.title = original;
    else target.removeAttribute("title");
  });
  for (const handle of clone.querySelectorAll?.(`.${COL_RESIZE_CLASS}.kbd-focus`) ?? []) handle.classList.remove("kbd-focus");
  return clone.innerHTML;
}

/**
 * Resolves the table and column for a table command. While the expanded table is open, cells
 * outside `expandedHost` are mapped to the matching duplicate table index and column in the host.
 */
export function resolveTableColumnTarget({ node, root, expandedHost = null, expandedIndex = null } = {}) {
  const el = node?.nodeType === 1 ? node : node?.parentElement;
  const cell = el?.closest?.("td, th") ?? null;
  if (!cell) return null;
  if (expandedHost) {
    if (expandedHost.contains(cell)) {
      const table = cell.closest("table");
      if (!table || !expandedHost.contains(table)) return null;
      const col = columnIndexOfCell(cell);
      return col >= 0 ? { cell, table, col } : null;
    }
    if (!root?.contains(cell)) return null;
    const sourceTable = cell.closest("table");
    const sourceIndex = Number(sourceTable?.dataset?.tableIndex ?? -1);
    if (!sourceTable || sourceIndex < 0) return null;
    if (expandedIndex != null && sourceIndex !== expandedIndex) return null;
    const col = columnIndexOfCell(cell);
    if (col < 0) return null;
    const hostTable = expandedHost.querySelector(`table[data-table-index="${sourceIndex}"]`);
    if (!hostTable) return null;
    const handle = handleForColumn(hostTable, col);
    return { cell: handle?.closest?.("th, td") ?? null, table: hostTable, col };
  }
  if (!root?.contains(cell)) return null;
  const table = cell.closest("table");
  const col = columnIndexOfCell(cell);
  return table && col >= 0 ? { cell, table, col } : null;
}

/** Sets the full cell text as a native title only while hovering a truncated cell. */
export function handleTableTooltipHover(e) {
  const cell = e?.target?.closest?.("th, td");
  if (!cell) return;
  if (e.type === "mouseover") {
    if (cell.contains(e.relatedTarget)) return;
    if (!cell.closest("table.cells-truncate")) return;
    if (!hoveredTitles.has(cell)) hoveredTitles.set(cell, cell.getAttribute("title"));
    activeHoverCells.add(cell);
    const text = cell.textContent ?? "";
    if (text) cell.title = text;
    else cell.removeAttribute("title");
    return;
  }
  if (e.type === "mouseout" && !cell.contains(e.relatedTarget)) restoreHoveredTitle(cell);
}

/** Truncates every cell to one line, or restores wrapping; tooltips are added on hover only. */
export function applyTableCellWrap(table, mode) {
  if (!table) return;
  clearHoverTooltips(table);
  const truncate = mode === "truncate";
  table.classList.toggle("cells-truncate", truncate);
  table.classList.toggle("cells-wrap", !truncate);
  for (const cell of table.querySelectorAll("th, td")) {
    if (cell.dataset.capyTitle !== "1") continue;
    if (cell.dataset.capyOrigTitle != null) cell.title = cell.dataset.capyOrigTitle;
    else cell.removeAttribute("title");
    delete cell.dataset.capyTitle;
    delete cell.dataset.capyOrigTitle;
  }
}

export function readTableWidths(table) {
  let raw;
  try { raw = table?.dataset?.colWidths ? JSON.parse(table.dataset.colWidths) : undefined; } catch { return undefined; }
  if (!Array.isArray(raw)) return undefined;
  return normalizeColumnWidths(raw);
}

export function writeTableWidths(table, widths) {
  if (!table) return;
  if (!Array.isArray(widths)) {
    delete table.dataset.colWidths;
    return;
  }
  table.dataset.colWidths = JSON.stringify(normalizeColumnWidths(widths));
}
