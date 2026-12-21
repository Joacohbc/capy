// @vitest-environment happy-dom
import { describe, expect, it, vi } from "vitest";
import { MAX_COL_WIDTH, MIN_COL_WIDTH, scaleWidthsToFit } from "@/viewers/tableWidths.js";
import {
  applyTableCellWrap,
  applyTableColumnWidths,
  clearHoverTooltips,
  clearResizeFocus,
  columnIndexOfCell,
  ensureColumnHandles,
  handleForColumn,
  handleTableTooltipHover,
  measureColumnWidths,
  measureNaturalColumnWidths,
  ownRowsOf,
  prepareTableMeasureClone,
  readTableWidths,
  resolveTableColumnTarget,
  snapshotInnerHtml,
  tableColumnCount,
  TABLE_MEASURE_CLASS,
  writeTableWidths,
} from "@/viewers/tableDom.js";

function mountTable(html) {
  const root = document.createElement("div");
  root.innerHTML = html;
  document.body.replaceChildren(root);
  return root.querySelector("table");
}

describe("tableDom columns", () => {
  it("counts own rows and colspan, ignoring nested tables", () => {
    const table = mountTable(`
      <table>
        <thead><tr><th colspan="2">Both</th><th>C</th></tr></thead>
        <tbody>
          <tr><td><table><tr><td>n1</td><td>n2</td><td>n3</td></tr></table></td><td>b</td><td>c</td></tr>
        </tbody>
      </table>`);
    expect(ownRowsOf(table)).toHaveLength(2);
    expect(tableColumnCount(table)).toBe(3);
    ensureColumnHandles(table, { label: "Resize column" });
    const cols = [...table.querySelectorAll(".col-resize")].map((handle) => handle.dataset.col);
    expect(cols).toEqual(["1", "2"]);
    expect(measureColumnWidths(table)).toHaveLength(3);
  });

  it("adds accessible handle values and updates them with widths", () => {
    const table = mountTable("<table><tr><th>A</th><th>B</th><th>C</th></tr></table>");
    ensureColumnHandles(table, { label: "Resize column" });
    const [first] = table.querySelectorAll(".col-resize");
    expect(first.getAttribute("role")).toBe("separator");
    expect(first.getAttribute("aria-orientation")).toBe("vertical");
    expect(first.getAttribute("aria-valuemin")).toBe(String(MIN_COL_WIDTH));
    expect(first.getAttribute("aria-valuemax")).toBe(String(MAX_COL_WIDTH));
    expect(first.getAttribute("aria-label")).toBe("Resize column");
    applyTableColumnWidths(table, [100, 200, 300]);
    expect(table.style.tableLayout).toBe("fixed");
    expect(table.querySelectorAll("colgroup col")).toHaveLength(3);
    expect([...table.querySelectorAll(".col-resize")].map((h) => h.getAttribute("aria-valuenow"))).toEqual(["100", "200", "300"]);
    const handles = [...table.querySelectorAll(".col-resize")];
    expect(handles[0].getAttribute("aria-valuenow")).toBe("100");
    applyTableColumnWidths(table, [null, null, null]);
    expect(table.querySelector("colgroup")).toBeNull();
    expect(table.classList.contains("table-resized")).toBe(false);
  });

  it("prepares an off-screen measurement clone without handles or colgroup", () => {
    const table = mountTable("<table><colgroup data-capy-cols='1'><col></colgroup><thead><tr><th>Nombre</th><th>Detalle</th></tr></thead><tbody><tr><td>Ana</td><td>Texto</td></tr></tbody></table>");
    ensureColumnHandles(table, { label: "Resize column" });
    table.classList.add("cells-truncate");
    const clone = prepareTableMeasureClone(table);
    try {
      expect(clone.parentElement).toBe(table.parentElement);
      expect(clone.classList.contains(TABLE_MEASURE_CLASS)).toBe(true);
      expect(clone.classList.contains("cells-truncate")).toBe(false);
      expect(clone.querySelector(".col-resize")).toBeNull();
      expect(clone.querySelector("colgroup")).toBeNull();
      expect(clone.querySelector("th").style.whiteSpace).toBe("nowrap");
      expect(clone.style.position).toBe("absolute");
    } finally {
      clone.remove();
    }
  });

  it("clears programmatic keyboard focus marks before snapshots", () => {
    const table = mountTable("<table><tr><th>A</th></tr></table>");
    ensureColumnHandles(table, { label: "Resize column" });
    const handle = table.querySelector(".col-resize");
    handle.classList.add("kbd-focus");
    expect(table.innerHTML).toContain("kbd-focus");
    clearResizeFocus(table);
    expect(handle.classList.contains("kbd-focus")).toBe(false);
    expect(table.innerHTML).not.toContain("kbd-focus");
  });

  it("takes the fast snapshot path without cloning when there is no transient state", () => {
    const table = mountTable("<table><tr><th>Header</th></tr><tr><td>Text</td></tr></table>");
    ensureColumnHandles(table, { label: "Resize column" });
    const spy = vi.spyOn(table, "cloneNode");
    expect(snapshotInnerHtml(table)).toBe(table.innerHTML);
    expect(spy).not.toHaveBeenCalled();
    spy.mockRestore();
  });

  it("drops removed hovered cells so later snapshots use the fast path again", () => {
    const table = mountTable("<table><tr><th>Header</th></tr><tr><td>Text</td></tr></table>");
    applyTableCellWrap(table, "truncate");
    const cell = table.querySelector("td");
    handleTableTooltipHover({ type: "mouseover", target: cell, relatedTarget: null });
    cell.remove();
    snapshotInnerHtml(table);
    table.querySelector("tr").append(cell);
    const spy = vi.spyOn(table, "cloneNode");
    expect(snapshotInnerHtml(table)).toBe(table.innerHTML);
    expect(spy).not.toHaveBeenCalled();
    spy.mockRestore();
  });

  it("serializes snapshots without transient focus/title state and leaves the live DOM intact", () => {
    const table = mountTable("<table><tr><th>Header</th></tr><tr><td>Text</td></tr></table>");
    ensureColumnHandles(table, { label: "Resize column" });
    applyTableCellWrap(table, "truncate");
    const handle = table.querySelector(".col-resize");
    const cell = table.querySelector("td");
    handle.classList.add("kbd-focus");
    handle.focus();
    handleTableTooltipHover({ type: "mouseover", target: cell, relatedTarget: null });
    const spy = vi.spyOn(table, "cloneNode");
    const html = snapshotInnerHtml(table);
    expect(spy).toHaveBeenCalledTimes(1);
    expect(html).not.toContain("kbd-focus");
    expect(html).not.toContain('title="Text"');
    expect(handle.classList.contains("kbd-focus")).toBe(true);
    expect(cell.title).toBe("Text");
    spy.mockRestore();
  });

  it("maps hidden docked cells to the matching expanded table column and ignores other tables", () => {
    const root = document.createElement("div");
    root.innerHTML = `
      <table data-table-index="0"><thead><tr><th>A</th><th>B</th></tr></thead><tbody><tr><td>1</td><td>2</td></tr></tbody></table>
      <table data-table-index="1"><thead><tr><th>C</th></tr></thead><tbody><tr><td>3</td></tr></tbody></table>`;
    const host = document.createElement("div");
    const clone = root.querySelector('table[data-table-index="0"]').cloneNode(true);
    host.appendChild(clone);
    document.body.replaceChildren(root, host);
    ensureColumnHandles(clone, { label: "Resize column" });
    const hiddenCell = root.querySelector('table[data-table-index="0"] tbody td:nth-child(2)');
    const mapped = resolveTableColumnTarget({ node: hiddenCell, root, expandedHost: host, expandedIndex: 0 });
    expect(mapped.table).toBe(clone);
    expect(mapped.col).toBe(1);
    expect(mapped.cell).toBe(clone.querySelectorAll("th")[1]);
    const otherTableCell = root.querySelector('table[data-table-index="1"] tbody td');
    expect(resolveTableColumnTarget({ node: otherTableCell, root, expandedHost: host, expandedIndex: 0 })).toBeNull();
    const cloneCell = clone.querySelectorAll("tbody td")[0];
    const direct = resolveTableColumnTarget({ node: cloneCell, root, expandedHost: host, expandedIndex: 0 });
    expect(direct.table).toBe(clone);
    expect(direct.cell).toBe(cloneCell);
    expect(direct.col).toBe(0);
  });

  it("maps cells to their column handle and measures natural widths with colspan-aware mapping", () => {
    const table = mountTable("<table><thead><tr><th>Nombre</th><th>Detalle</th></tr></thead><tbody><tr><td>Ana</td><td>Texto largo</td></tr></tbody></table>");
    const [nameHead, detailHead] = table.querySelectorAll("th");
    const [nameCell, detailCell] = table.querySelectorAll("td");
    const widths = new Map([["Nombre", 65], ["Detalle", 120], ["Ana", 30], ["Texto largo", 500]]);
    const spy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function () {
      const width = widths.get(this.textContent) ?? 0;
      return { width, height: 20, top: 0, left: 0, right: width, bottom: 20, x: 0, y: 0, toJSON: () => ({}) };
    });
    try {
      ensureColumnHandles(table, { label: "Resize column" });
      expect(columnIndexOfCell(nameCell)).toBe(0);
      expect(columnIndexOfCell(detailCell)).toBe(1);
      expect(handleForColumn(table, 0)).toBe(nameHead.querySelector(".col-resize"));
      expect(handleForColumn(table, 1)).toBe(detailHead.querySelector(".col-resize"));
      expect(measureNaturalColumnWidths(table)).toEqual({ headers: [66, 121], contents: [66, 501] });
    } finally {
      spy.mockRestore();
    }
  });

  it("keeps fitted display widths out of persisted colWidths until the user resizes", () => {
    const table = mountTable("<table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>");
    ensureColumnHandles(table, { label: "Resize column" });
    applyTableColumnWidths(table, scaleWidthsToFit([100, 100], 200));
    applyTableCellWrap(table, "truncate");
    expect(table.dataset.colWidths).toBeUndefined();
    expect(readTableWidths(table)).toBeUndefined();
    writeTableWidths(table, [120, 80]);
    expect(readTableWidths(table)).toEqual([120, 80]);
  });
});

describe("tableDom cell wrap and tooltips", () => {
  it("toggles truncate/wrap classes without storing titles and shows tooltips on hover", () => {
    const table = mountTable("<table><tr><th>Header</th></tr><tr><td>Long cell text</td></tr></table>");
    const cell = table.querySelector("td");
    applyTableCellWrap(table, "truncate");
    expect(table.classList.contains("cells-truncate")).toBe(true);
    expect(table.classList.contains("cells-wrap")).toBe(false);
    expect(cell.hasAttribute("title")).toBe(false);

    handleTableTooltipHover({ type: "mouseover", target: cell, relatedTarget: null });
    expect(cell.title).toBe("Long cell text");
    handleTableTooltipHover({ type: "mouseout", target: cell, relatedTarget: null });
    expect(cell.hasAttribute("title")).toBe(false);

    cell.title = "Original";
    handleTableTooltipHover({ type: "mouseover", target: cell, relatedTarget: null });
    expect(cell.title).toBe("Long cell text");
    clearHoverTooltips(table);
    expect(cell.title).toBe("Original");

    handleTableTooltipHover({ type: "mouseover", target: cell, relatedTarget: null });
    applyTableCellWrap(table, "wrap");
    expect(cell.title).toBe("Original");
    expect(table.classList.contains("cells-wrap")).toBe(true);
    expect(table.classList.contains("cells-truncate")).toBe(false);
  });
});
