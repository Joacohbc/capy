// Click-to-expand for tables and rendered diagrams in MarkdownViewer.
// Pure click decisions plus DOM helpers that only move or clone nodes that are already in the
// sanitized document: nothing here parses HTML (.docs/security.md §3).
import { svgIcon } from "@/icons/catalog.js";

/** Pointer travel (px) between mousedown and click above which the click was a drag/selection/pan. */
export const CLICK_MOVE_TOLERANCE = 4;

/** Delay before opening, so the first click of a double-click (select a word) does not open it. */
/** Matches GTK's default double-click interval (400 ms). */
export const EXPAND_CLICK_DELAY_MS = 400;

/** Clicks on or inside these elements keep their own meaning and never expand. */
export const EXPAND_BLOCKERS = [
  "a[href]",
  "button",
  "input",
  "textarea",
  "select",
  "summary",
  "label",
  '[contenteditable=""]',
  '[contenteditable="true"]',
  ".code-toolbar",
  ".mmd-toolbar",
  ".md-table-toolbar",
  ".md-expand-btn",
  ".col-resize",
].join(", ");

/** True when the pointer travelled far enough between `start` and `end` to not be a plain click. */
export function pointerMoved(start, end, tolerance = CLICK_MOVE_TOLERANCE) {
  if (!start || !end) return false;
  return Math.hypot(end.x - start.x, end.y - start.y) >= tolerance;
}

/**
 * Whether a click on an expandable block should open the expanded view: a plain, unmodified,
 * single primary click that did not move, leaves no text selection and is not on a control.
 */
export function shouldExpandOnClick({
  button = 0,
  detail = 1,
  moved = false,
  selection = false,
  blocked = false,
  modifier = false,
  defaultPrevented = false,
} = {}) {
  return button === 0 && detail <= 1 && !moved && !selection && !blocked && !modifier && !defaultPrevented;
}

/**
 * Whether a click that ended at `upAt` should open the expanded view: a resize drag swallows the
 * trailing click (`suppressed`) and pointer travel since `downAt` is not a plain click.
 */
export function shouldExpandAfterPointer({
  downAt = null,
  upAt = null,
  suppressed = false,
  tolerance = CLICK_MOVE_TOLERANCE,
  moved = false,
  ...click
} = {}) {
  if (suppressed) return false;
  return shouldExpandOnClick({ ...click, moved: moved || pointerMoved(downAt, upAt, tolerance) });
}

function elementOf(node) {
  if (!node) return null;
  return node.nodeType === 1 ? node : node.parentElement ?? null;
}

/** True when `target` sits on a link, button, input, code toolbar or diagram zoom toolbar. */
export function isExpandBlocked(target, root) {
  const el = elementOf(target);
  if (!el) return true;
  const hit = el.closest(EXPAND_BLOCKERS);
  return Boolean(hit && (!root || root.contains(hit)));
}

/** The outermost `<table>` containing `el` inside `root`, or null. */
function outermostTable(el, root) {
  let found = null;
  for (let cur = el; cur && cur !== root; cur = cur.parentElement) {
    if (cur.tagName === "TABLE") found = cur;
  }
  return found;
}

/**
 * The block a click on `target` would expand: `{ kind: "diagram", el }` for a rendered Mermaid
 * block, `{ kind: "table", el }` for the outermost table, or null.
 */
export function expandTargetOf(target, root) {
  const el = elementOf(target);
  if (!el || !root || !root.contains(el) || el === root) return null;
  const diagram = el.closest(".mermaid-block");
  if (diagram && root.contains(diagram)) {
    return diagram.querySelector(".mmd-viewport .mmd-drawing") ? { kind: "diagram", el: diagram } : null;
  }
  const table = outermostTable(el, root);
  return table ? { kind: "table", el: table } : null;
}

function wrapWith(doc, node, className) {
  const wrap = doc.createElement("div");
  wrap.className = className;
  node.parentNode.insertBefore(wrap, node);
  wrap.appendChild(node);
  return wrap;
}

/** Outermost `<table>` elements of a document, in DOM order (nested raw HTML tables stay inside). */
export function topLevelTables(root) {
  const out = [];
  if (!root) return out;
  for (const table of root.querySelectorAll("table")) {
    const outer = table.parentElement?.closest("table");
    if (outer && root.contains(outer)) continue;
    out.push(table);
  }
  return out;
}

/**
 * Gives every top-level table a `.table-frame > .table-wrap > table` structure plus a hover
 * toolbar with a wrap toggle and an "expand" button, so wide tables can break out of the prose
 * column (CSS) and be opened in the expanded view. Idempotent; covers local tables (already in
 * `.table-wrap`), raw HTML tables and GitHub-rendered ones. Frames that are direct children of
 * `root` also get a `.table-bleed` parent, the only ones allowed to grow past the prose column.
 * Returns the number of frames created.
 */
export function frameTables(root, { title = "", doc = root?.ownerDocument } = {}) {
  if (!root || !doc) return 0;
  let created = 0;
  topLevelTables(root).forEach((table, index) => {
    table.dataset.tableIndex = String(index);
    let wrap = table.parentElement;
    if (!wrap?.classList.contains("table-wrap")) wrap = wrapWith(doc, table, "table-wrap");
    if (wrap.parentElement?.classList.contains("table-frame")) return;
    const frame = wrapWith(doc, wrap, "table-frame");
    if (frame.parentElement === root) wrapWith(doc, frame, "table-bleed");
    const bar = doc.createElement("div");
    bar.className = "md-table-toolbar";
    const wrapBtn = doc.createElement("button");
    wrapBtn.type = "button";
    wrapBtn.className = "md-wrap-btn";
    const btn = doc.createElement("button");
    btn.type = "button";
    btn.className = "md-expand-btn";
    btn.append(svgIcon("maximize", 14));
    btn.title = title;
    btn.setAttribute("aria-label", title);
    bar.append(wrapBtn, btn);
    frame.appendChild(bar);
    created++;
  });
  return created;
}

/**
 * Deep clone of an already-sanitized table for the expanded view, without in-document search
 * marks (their text is kept). Never re-parses HTML.
 */
export function cloneTableForExpand(table) {
  const clone = table.cloneNode(true);
  for (const mark of clone.querySelectorAll("mark[data-md-find]")) {
    mark.replaceWith(...mark.childNodes);
  }
  clone.normalize();
  clone.removeAttribute("id");
  for (const el of clone.querySelectorAll("[id]")) el.removeAttribute("id");
  return clone;
}

/**
 * Where Tab should move focus to keep it inside a modal: wraps from the last focusable to the
 * first (or first to last with Shift), and pulls focus back in when it is outside. Null means the
 * browser's default move stays inside.
 */
export function focusTrapTarget(focusables, active, shift = false) {
  if (!focusables.length) return null;
  const first = focusables[0];
  const last = focusables[focusables.length - 1];
  const idx = focusables.indexOf(active);
  if (idx === -1) return shift ? last : first;
  if (shift && idx === 0) return last;
  if (!shift && idx === focusables.length - 1) return first;
  return null;
}
