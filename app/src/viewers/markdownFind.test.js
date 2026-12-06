// @vitest-environment happy-dom
import { describe, expect, it, vi } from "vitest";
import {
  activateMatch,
  applyHighlights,
  clearHighlights,
  extractSelectionQuery,
  FIND_DEBOUNCE_MS,
  findTextRanges,
  MAX_FIND_MATCHES,
  MAX_PREFILL_CHARS,
  stepMatchIndex,
} from "@/viewers/markdownFind.js";

describe("findTextRanges", () => {
  it("finds case-insensitive and case-sensitive literal matches", () => {
    expect(findTextRanges("Alpha beta ALPHA alpha", "alpha")).toEqual({
      matches: [
        { start: 0, end: 5 },
        { start: 11, end: 16 },
        { start: 17, end: 22 },
      ],
      truncated: false,
    });
    expect(findTextRanges("Alpha beta ALPHA alpha", "Alpha", { caseSensitive: true })).toEqual({
      matches: [{ start: 0, end: 5 }],
      truncated: false,
    });
  });

  it("treats regex metacharacters as literal text and returns empty on blank query", () => {
    expect(findTextRanges("a+b (c) [d] $1", "(c) [d]")).toEqual({
      matches: [{ start: 4, end: 11 }],
      truncated: false,
    });
    expect(findTextRanges("hello", "")).toEqual({ matches: [], truncated: false });
    expect(findTextRanges("aaaa", "aa").matches).toEqual([
      { start: 0, end: 2 },
      { start: 2, end: 4 },
    ]);
  });

  it("caps matches at maxMatches and flags truncation", () => {
    const res = findTextRanges("x ".repeat(12), "x", { maxMatches: 5 });
    expect(res.matches).toHaveLength(5);
    expect(res.truncated).toBe(true);
    expect(MAX_FIND_MATCHES).toBe(1000);
    expect(FIND_DEBOUNCE_MS).toBeGreaterThanOrEqual(300);
  });
});

describe("stepMatchIndex", () => {
  it("wraps circularly and handles empty totals", () => {
    expect(stepMatchIndex(0, 0, 1)).toBe(-1);
    expect(stepMatchIndex(-1, 3, 1)).toBe(0);
    expect(stepMatchIndex(-1, 3, -1)).toBe(2);
    expect(stepMatchIndex(2, 3, 1)).toBe(0);
    expect(stepMatchIndex(0, 3, -1)).toBe(2);
    expect(stepMatchIndex(1, 3, 1)).toBe(2);
  });
});

describe("extractSelectionQuery", () => {
  it("extracts trimmed single-line selection inside container up to MAX_PREFILL_CHARS", () => {
    const container = document.createElement("article");
    const p = document.createElement("p");
    p.textContent = "hello world";
    container.appendChild(p);
    const outside = document.createElement("div");
    outside.textContent = "outside";

    expect(extractSelectionQuery(null, container)).toBe("");
    expect(extractSelectionQuery({ isCollapsed: true, anchorNode: p.firstChild, toString: () => "hello" }, container)).toBe("");
    expect(extractSelectionQuery({ isCollapsed: false, anchorNode: outside.firstChild, toString: () => "outside" }, container)).toBe("");
    expect(extractSelectionQuery({ isCollapsed: false, anchorNode: p.firstChild, toString: () => "  hello\nsecond line  " }, container)).toBe("hello");

    const huge = "a".repeat(MAX_PREFILL_CHARS + 50);
    expect(extractSelectionQuery({ isCollapsed: false, anchorNode: p.firstChild, toString: () => huge }, container)).toHaveLength(MAX_PREFILL_CHARS);
  });
});

describe("applyHighlights & clearHighlights", () => {
  it("highlights across inline elements without bridging separate blocks", () => {
    const root = document.createElement("article");
    root.innerHTML = `
      <p>Hello <strong>bold</strong> world</p>
      <p>foo</p><p>bar</p>
      <div class="code-block">
        <div class="code-toolbar"><span class="code-lang">js</span><button class="copy-btn">Copiar</button></div>
        <pre><code><span>const</span> <span>bold</span> = 1;</code></pre>
      </div>
    `;

    const res = applyHighlights(root, "Hello bold");
    expect(res.total).toBe(1);
    expect(res.groups[0]).toHaveLength(2);
    expect(res.groups[0].map((m) => m.textContent).join("")).toBe("Hello bold");

    const bridge = applyHighlights(root, "foobar");
    expect(bridge.total).toBe(0);

    const codeHit = applyHighlights(root, "const bold");
    expect(codeHit.total).toBe(1);
    expect(codeHit.groups[0].map((m) => m.textContent).join("")).toBe("const bold");
  });

  it("skips toolbars, mermaid blocks, svgs, and preserves user-authored <mark> tags", () => {
    const root = document.createElement("article");
    root.innerHTML = `
      <p>Keep <mark class="author">Copiar</mark> here.</p>
      <div class="code-block">
        <div class="code-toolbar"><button class="copy-btn">Copiar</button></div>
        <pre><code>Copiar</code></pre>
      </div>
      <div class="mermaid-block">
        <div class="mmd-toolbar"><button>Copiar</button></div>
        <div class="mmd-viewport"><svg><text>Copiar</text></svg></div>
      </div>
    `;

    const res = applyHighlights(root, "Copiar");
    expect(res.total).toBe(2);
    expect(root.querySelector(".code-toolbar mark[data-md-find]")).toBeNull();
    expect(root.querySelector(".mermaid-block mark[data-md-find]")).toBeNull();
    expect(root.querySelector("mark.author")).not.toBeNull();

    clearHighlights(root);
    expect(root.querySelectorAll("mark[data-md-find]")).toHaveLength(0);
    expect(root.querySelector("mark.author")?.textContent).toBe("Copiar");
  });

  it("activates a match, opens closed ancestor <details>, and scrolls into view", () => {
    const root = document.createElement("article");
    root.innerHTML = `
      <p>target one</p>
      <details><summary>More</summary><p>target two</p></details>
    `;

    const res = applyHighlights(root, "target");
    expect(res.total).toBe(2);
    const details = root.querySelector("details");
    expect(details.open).toBe(false);

    const scrollSpy = vi.fn();
    res.groups[1][0].scrollIntoView = scrollSpy;

    activateMatch(res.groups, -1, 0);
    expect(res.groups[0][0].classList.contains("md-find-current")).toBe(true);

    activateMatch(res.groups, 0, 1);
    expect(res.groups[0][0].classList.contains("md-find-current")).toBe(false);
    expect(res.groups[1][0].classList.contains("md-find-current")).toBe(true);
    expect(details.open).toBe(true);
    expect(scrollSpy).toHaveBeenCalledTimes(1);
    expect(scrollSpy).toHaveBeenCalledWith({ block: "center", inline: "nearest" });
  });
});
