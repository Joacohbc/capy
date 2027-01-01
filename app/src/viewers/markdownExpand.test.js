// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import {
  CLICK_MOVE_TOLERANCE,
  cloneTableForExpand,
  EXPAND_CLICK_DELAY_MS,
  focusTrapTarget,
  expandTargetOf,
  frameTables,
  isExpandBlocked,
  pointerMoved,
  shouldExpandAfterPointer,
  shouldExpandOnClick,
} from "@/viewers/markdownExpand.js";
import { applyHighlights } from "@/viewers/markdownFind.js";
import { renderMarkdown, sanitizeGithubHtml } from "@/viewers/markdown.js";
import { applyTableColumnWidths, ensureColumnHandles } from "@/viewers/tableDom.js";

function mount(html) {
  const root = document.createElement("article");
  root.innerHTML = html;
  document.body.replaceChildren(root);
  return root;
}

const TABLE_MD = "| Rol | Admin |\n| --- | --- |\n| a [link](https://x.dev) | b |\n";

describe("pointerMoved", () => {
  it("treats travel under the tolerance as a click and missing points as no movement", () => {
    expect(pointerMoved({ x: 10, y: 10 }, { x: 12, y: 11 })).toBe(false);
    expect(pointerMoved({ x: 10, y: 10 }, { x: 10 + CLICK_MOVE_TOLERANCE, y: 10 })).toBe(true);
    expect(pointerMoved({ x: 0, y: 0 }, { x: 30, y: 40 })).toBe(true);
    expect(pointerMoved(null, { x: 5, y: 5 })).toBe(false);
  });
});

describe("shouldExpandOnClick", () => {
  it("opens only on a plain single primary click", () => {
    expect(shouldExpandOnClick({})).toBe(true);
    expect(shouldExpandOnClick({ button: 1 })).toBe(false);
    expect(shouldExpandOnClick({ detail: 2 })).toBe(false);
    expect(shouldExpandOnClick({ moved: true })).toBe(false);
    expect(shouldExpandOnClick({ selection: true })).toBe(false);
    expect(shouldExpandOnClick({ blocked: true })).toBe(false);
    expect(shouldExpandOnClick({ modifier: true })).toBe(false);
    expect(shouldExpandOnClick({ defaultPrevented: true })).toBe(false);
  });
});

describe("expandTargetOf / isExpandBlocked", () => {
  it("finds the outermost table and blocks links, buttons and toolbars", () => {
    const root = mount(renderMarkdown(TABLE_MD));
    frameTables(root, { title: "Expand table" });
    const cell = root.querySelector("td");
    const target = expandTargetOf(cell.firstChild, root);
    expect(target.kind).toBe("table");
    expect(target.el).toBe(root.querySelector("table"));
    expect(isExpandBlocked(cell, root)).toBe(false);
    expect(isExpandBlocked(root.querySelector("td a"), root)).toBe(true);
    expect(isExpandBlocked(root.querySelector(".md-expand-btn"), root)).toBe(true);
    expect(expandTargetOf(root, root)).toBe(null);
    expect(expandTargetOf(document.body, root)).toBe(null);
  });

  it("picks the outer table for nested raw HTML tables", () => {
    const root = mount("<table><tr><td><table><tr><td id='in'>x</td></tr></table></td></tr></table>");
    expect(expandTargetOf(root.querySelector("#in"), root).el).toBe(root.querySelector("table"));
  });

  it("expands rendered diagrams only, and blocks clicks on their zoom toolbar or code toolbar", () => {
    const root = mount(
      '<div class="mermaid-block" id="ok"><div class="mmd-toolbar"><button>+</button></div><div class="mmd-viewport"><div class="mmd-drawing" id="node"></div></div></div>' +
      '<div class="mermaid-block" id="raw"><pre><code>graph TD</code></pre></div>' +
      '<div class="code-block"><div class="code-toolbar"><span id="lang">js</span></div><pre><code>x</code></pre></div>',
    );
    const ok = expandTargetOf(root.querySelector("#node"), root);
    expect(ok).toEqual({ kind: "diagram", el: root.querySelector("#ok") });
    expect(expandTargetOf(root.querySelector("#raw code"), root)).toBe(null);
    expect(isExpandBlocked(root.querySelector(".mmd-toolbar button"), root)).toBe(true);
    expect(isExpandBlocked(root.querySelector("#lang"), root)).toBe(true);
    expect(expandTargetOf(root.querySelector(".code-block pre"), root)).toBe(null);
  });
});

describe("frameTables", () => {
  it("frames local, raw and GitHub tables once, with a titled expand button", () => {
    const local = mount(renderMarkdown(TABLE_MD) + "<table><tr><td>raw</td></tr></table>");
    expect(frameTables(local, { title: "Expand table" })).toBe(2);
    expect(frameTables(local, { title: "Expand table" })).toBe(0);
    const frames = local.querySelectorAll(".table-frame");
    expect(frames).toHaveLength(2);
    for (const frame of frames) {
      expect(frame.firstElementChild.className).toBe("table-wrap");
      expect(frame.firstElementChild.firstElementChild.tagName).toBe("TABLE");
      const btn = frame.querySelector("button.md-expand-btn");
      expect(btn.title).toBe("Expand table");
      expect(btn.getAttribute("aria-label")).toBe("Expand table");
    }
    expect(local.querySelectorAll(".table-wrap")).toHaveLength(2);

    const gh = mount(sanitizeGithubHtml("<table><thead><tr><th>A</th></tr></thead><tbody><tr><td>1</td></tr></tbody></table>"));
    expect(frameTables(gh, { title: "t" })).toBe(1);
    expect(gh.querySelector(".table-frame > .table-wrap > table")).not.toBe(null);
  });

  it("lets only tables that are direct children of the document break out", () => {
    const root = mount(renderMarkdown(TABLE_MD + "\n- item\n\n  " + TABLE_MD.replace(/\n(?=.)/g, "\n  ") + "\n> " + TABLE_MD.trim().replace(/\n/g, "\n> ")));
    expect(frameTables(root, { title: "t" })).toBe(3);
    const bleeds = root.querySelectorAll(".table-bleed");
    expect(bleeds).toHaveLength(1);
    expect(bleeds[0].parentElement).toBe(root);
    expect(bleeds[0].firstElementChild.className).toBe("table-frame");
    expect(root.querySelector("li .table-frame").parentElement.tagName).toBe("LI");
    expect(root.querySelector("blockquote .table-bleed")).toBe(null);
    expect(frameTables(root, { title: "t" })).toBe(0);
    expect(root.querySelectorAll(".table-bleed")).toHaveLength(1);
  });

  it("keeps the expand button out of in-document search", () => {
    const root = mount(renderMarkdown(TABLE_MD));
    frameTables(root, { title: "t" });
    expect(applyHighlights(root, "⛶").total).toBe(0);
  });

  it("builds a toolbar with wrap and expand buttons", () => {
    const root = mount(renderMarkdown(TABLE_MD));
    frameTables(root, { title: "t" });
    const frame = root.querySelector(".table-frame");
    expect(frame.querySelector(".md-table-toolbar button.md-wrap-btn")).not.toBeNull();
    expect(frame.querySelector(".md-table-toolbar button.md-expand-btn")).not.toBeNull();
  });

  it("draws the expand button as an icon with no text and keeps its labels", () => {
    const root = mount(renderMarkdown(TABLE_MD));
    frameTables(root, { title: "Expand table" });
    const btn = root.querySelector("button.md-expand-btn");
    expect(btn.querySelector("svg")).not.toBeNull();
    expect(btn.textContent.trim()).toBe("");
    expect(btn.title).toBe("Expand table");
    expect(btn.getAttribute("aria-label")).toBe("Expand table");
  });
});

describe("click timing and focus trap", () => {
  it("waits at least GTK's default double-click interval before opening", () => {
    expect(EXPAND_CLICK_DELAY_MS).toBeGreaterThanOrEqual(400);
  });

  it("wraps Tab inside the modal and pulls outside focus back in", () => {
    const [a, b, c] = ["a", "b", "c"].map((id) => ({ id }));
    const outside = { id: "x" };
    expect(focusTrapTarget([a, b, c], c, false)).toBe(a);
    expect(focusTrapTarget([a, b, c], a, true)).toBe(c);
    expect(focusTrapTarget([a, b, c], b, false)).toBe(null);
    expect(focusTrapTarget([a, b, c], b, true)).toBe(null);
    expect(focusTrapTarget([a, b, c], outside, false)).toBe(a);
    expect(focusTrapTarget([a, b, c], outside, true)).toBe(c);
    expect(focusTrapTarget([], a, false)).toBe(null);
  });
});

describe("cloneTableForExpand", () => {
  it("deep-clones the sanitized table without search marks or duplicate ids", () => {
    const root = mount(renderMarkdown(TABLE_MD) + '<table><tr><td id="dup">Admin</td></tr></table>');
    applyHighlights(root, "Admin");
    expect(root.querySelectorAll("mark[data-md-find]").length).toBeGreaterThan(0);
    const clone = cloneTableForExpand(root.querySelectorAll("table")[1]);
    expect(clone.querySelector("mark")).toBe(null);
    expect(clone.querySelector("[id]")).toBe(null);
    expect(clone.textContent).toBe("Admin");
    expect(root.querySelector("#dup")).not.toBe(null);
    const first = cloneTableForExpand(root.querySelector("table"));
    expect(first.querySelector("thead th").textContent).toBe("Rol");
    expect(first.querySelector("a").getAttribute("href")).toBe("https://x.dev");
  });

  it("carries column widths and resize handles into the expanded clone", () => {
    const root = mount(renderMarkdown(TABLE_MD));
    frameTables(root, { title: "t" });
    const table = root.querySelector("table");
    applyTableColumnWidths(table, [140, null]);
    ensureColumnHandles(table, { label: "Resize column" });
    const clone = cloneTableForExpand(table);
    expect(clone.style.tableLayout).toBe("fixed");
    expect(clone.querySelector("colgroup")).not.toBeNull();
    expect(clone.querySelectorAll(".col-resize")).toHaveLength(2);
  });
});

describe("MarkdownViewer column resize click guard", () => {
  it("does not expand when a click follows a column drag", () => {
    const downAt = { x: 100, y: 20 };
    const upAt = { x: 140, y: 20 };
    expect(shouldExpandAfterPointer({ downAt, upAt, suppressed: false })).toBe(false);
    expect(shouldExpandAfterPointer({ downAt, upAt: downAt, suppressed: true })).toBe(false);
    expect(shouldExpandAfterPointer({ downAt, upAt: downAt, suppressed: false })).toBe(true);
    expect(shouldExpandAfterPointer({ downAt, upAt: downAt, suppressed: false, button: 1 })).toBe(false);
    expect(shouldExpandAfterPointer({ downAt, upAt: downAt, suppressed: false, blocked: true })).toBe(false);
  });
});

describe("MarkdownViewer expanded view CSS", () => {
  const md = readFileSync(join(import.meta.dirname, "MarkdownViewer.svelte"), "utf8");
  it("covers the whole window from <body> and lets wide tables leave the prose column", () => {
    expect(md).toMatch(/\.md-expand \{[^}]*position: fixed;[^}]*inset: 0;/);
    expect(md).toContain("use:portal");
    expect(md).toMatch(/\.scroll \{[^}]*container: md-scroll \/ inline-size/);
    expect(md).toMatch(/\.table-bleed\) \{[^}]*margin: 1em calc\(50% - 50cqw \+ 16px\)/);
    expect(md).not.toMatch(/translateX\(-50%\)/);
    expect(md).toMatch(/\.md-expand \{[^}]*z-index: 40;/);
    expect(md).toMatch(/:global\(thead th\) \{ position: sticky; top: 0;/);
    expect(md).toMatch(/word-break: normal;\s*overflow-wrap: break-word;/);
    expect(md).not.toContain("overflow-wrap: anywhere");
  });
});
