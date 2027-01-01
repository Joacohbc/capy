import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { binaryViewer, viewerFor } from "@/viewers/kinds.js";
import { columnWidths, detectDelimiter, parseDelimited } from "@/viewers/csv.js";
import {
  clampDiagramZoom,
  fitDiagramZoom,
  hasSelection,
  MAX_MERMAID,
  MAX_MERMAID_CHARS,
  mermaidConfig,
  parseViewBox,
  renderMarkdown,
  resolveRelative,
  sanitizeGithubHtml,
  selectAllContents,
  slugifyHeading,
  stepDiagramZoom,
} from "@/viewers/markdown.js";
import { highlightCode, styleForSpec } from "@/viewers/codeHighlight.js";

describe("viewerFor", () => {
  it("maps extensions to viewers", () => {
    expect(viewerFor("/a/Logo.SVG")).toBe("image");
    expect(viewerFor("/a/doc.pdf")).toBe("pdf");
    expect(viewerFor("/a/idea.carpi")).toBe("note");
    expect(viewerFor("/a/idea.capynote")).toBe("note");
    expect(viewerFor("/a/data.tsv")).toBe("csv");
    expect(viewerFor("/a/README.md")).toBe("markdown");
    expect(viewerFor("/a/main.rs")).toBe(null);
    expect(viewerFor("/a/.png")).toBe(null);
    expect(binaryViewer("/x.pdf")).toBe("pdf");
    expect(binaryViewer("/x.csv")).toBe(null);
  });
});

describe("csv", () => {
  it("parses quotes, escaped quotes, embedded newlines and CRLF", () => {
    const { rows, columns } = parseDelimited('a,b,c\r\n1,"x, y","say ""hi"""\n2,"multi\nline",\n', ",");
    expect(rows).toEqual([["a", "b", "c"], ["1", "x, y", 'say "hi"'], ["2", "multi\nline", ""]]);
    expect(columns).toBe(3);
  });

  it("caps rows and columns", () => {
    const text = Array.from({ length: 10 }, (_, i) => Array.from({ length: 8 }, (_, j) => `${i}${j}`).join(",")).join("\n");
    const r = parseDelimited(text, ",", 3, 5);
    expect(r.rows.length).toBe(3);
    expect(r.columns).toBe(5);
    expect(r.truncated).toBe(true);
    expect(parseDelimited("a,b\n1,2", ",").truncated).toBe(false);
  });

  it("detects delimiters and sizes columns", () => {
    expect(detectDelimiter("a;b;c\n1;2;3")).toBe(";");
    expect(detectDelimiter("a,b", "/x.TSV")).toBe("\t");
    expect(detectDelimiter("a\tb\tc")).toBe("\t");
    expect(columnWidths([["ab", "x".repeat(100)]], 2)).toEqual([50, 320]);
  });
});

describe("markdown", () => {
  it("shows the properties at the start as they are, not as a title", () => {
    const file = (text) => renderMarkdown(text, { hasProperties: true });
    const html = file("---\nname: deploy\ndescription: a <b>\n---\n# Deploy\n");
    expect(html).toContain('<code class="language-yaml" data-lang="yaml">name: deploy\ndescription: a &lt;b&gt;</code>');
    expect(html).not.toContain("<h2");
    expect(html).toContain('<h1 id="deploy">Deploy</h1>');
    expect(file("---\r\nname: x\r\n---\r\n")).toContain("name: x</code>");
    expect(file("---\n\ntext\n\n---\n")).not.toContain("front-matter");
    expect(file("text\n\n---\nname: x\n---\n")).not.toContain("front-matter");
    expect(file("---\n# note\n\"name\": x\n---\n")).toContain("front-matter");
    expect(renderMarkdown("---\nNote: x\n- **a**\n---\n"), "a message is not a file").toContain("<strong>a</strong>");
  });

  it("strips handlers from raw html and drops unsafe links", () => {
    const html = renderMarkdown('# T\n\n<img src=x onerror="alert(1)">\n\n[a](javascript:alert(1)) [b](https://x.dev) ![i](./pic.png)');
    expect(html).toContain('<h1 id="t">T</h1>');
    expect(html).not.toContain("onerror");
    expect(html).toContain('<img data-src="x">');
    expect(html).not.toContain("javascript:");
    expect(html).toContain('<a href="https://x.dev">b</a>');
    expect(html).toContain('<img data-src="./pic.png" alt="i">');
  });

  it("keeps GitHub-style layout html: centered paragraphs, sized images, entities", () => {
    const html = renderMarkdown('<p align="center">\n  <img src="assets/a.svg" width="96" alt="A">\n  &nbsp;\n  <a href="https://x.dev"><img src="b.png" height="20"></a>\n</p>\n\nline<br>break <kbd>Ctrl</kbd>');
    expect(html).toContain('<p align="center">');
    expect(html).toContain('<img data-src="assets/a.svg" width="96" alt="A">');
    expect(html).toContain("&nbsp;");
    expect(html).toContain('<a href="https://x.dev"><img data-src="b.png" height="20"></a>');
    expect(html).toContain("line<br>break <kbd>Ctrl</kbd>");
  });

  it("drops scripts, handlers, styles and unsafe urls from allowed html", () => {
    const html = renderMarkdown('<div align="center" onclick="x()" style="color:red"><a href="javascript:alert(1)">a</a><img src="javascript:x" width="9 onerror=y"></div>\n\n<script>alert(1)</script>\n\n<iframe src="https://x"></iframe>');
    expect(html).toContain('<div align="center"><a>a</a><img></div>');
    expect(html).not.toMatch(/onclick|style=|javascript:|onerror|<script|<iframe/);
    expect(html).toContain("&lt;script&gt;");
  });

  it("resolves relative paths", () => {
    expect(resolveRelative("/r/docs/a.md", "../img/x.png")).toBe("/r/img/x.png");
    expect(resolveRelative("/r/a.md", "b.md#sec")).toBe("/r/b.md");
    expect(resolveRelative("/r/a.md", "https://x")).toBe(null);
    expect(resolveRelative("/r/a.md", "#top")).toBe(null);
  });

  it("wraps mermaid blocks and regular code blocks cleanly without executing raw html", () => {
    const html = renderMarkdown("```mermaid\nerDiagram\n  A ||--o{ B : \"<script>x</script>\"\n```\n\n```js\nconst x = 1;\n```");
    expect(html).toContain('<div class="mermaid-block"><pre><code class="language-mermaid">');
    expect(html).toContain("&lt;script&gt;x&lt;/script&gt;");
    expect(html).not.toContain("<script>");
    expect(html).toContain('<div class="code-block" data-lang="js">');
    expect(html).toContain('data-lang="js"');
  });

  it("renders GitHub alerts with semantic classes and leaves plain blockquotes intact", () => {
    const html = renderMarkdown("> [!NOTE]\n> Useful info.\n\n> [!WARNING]\n> Be careful.\n\n> Regular quote.", {
      alertLabels: { note: "Nota", warning: "Advertencia" },
    });
    expect(html).toContain('class="md-alert md-alert-note"');
    expect(html).toContain('<p class="md-alert-title">Nota</p>');
    expect(html).toContain('class="md-alert md-alert-warning"');
    expect(html).toContain('<p class="md-alert-title">Advertencia</p>');
    expect(html).toContain("<blockquote>\n<p>Regular quote.</p>\n</blockquote>");
  });

  it("renders footnotes outside code blocks and leaves undefined references untouched", () => {
    const src = "Text[^1] and [^missing] and `[^1]`.\n\n```\n[^1]\n```\n\n[^1]: First note.\n";
    const html = renderMarkdown(src);
    expect(html).toContain('<sup class="fn-ref"><a href="#fn-1" id="fnref-1">[1]</a></sup>');
    expect(html).toContain("[^missing]");
    expect(html).toContain("<code>[^1]</code>");
    expect(html).toContain('<section class="footnotes">');
    expect(html).toContain('<li id="fn-1">');
    expect(html).toContain('href="#fnref-1"');
  });

  it("wraps GFM tables, marks task lists, and generates unique heading slugs", () => {
    const html = renderMarkdown("# Intro\n\n## Security §2.4!\n\n## Intro\n\n- [x] Done\n- [ ] Todo\n\n| A | B |\n| - | - |\n| 1 | 2 |\n");
    expect(html).toContain('<h1 id="intro">Intro</h1>');
    expect(html).toContain('<h2 id="security-24">Security §2.4!</h2>');
    expect(html).toContain('<h2 id="intro-1">Intro</h2>');
    expect(html).toContain('class="task-list"');
    expect(html).toContain('class="task-item"');
    expect((html.match(/type="checkbox"/g) ?? []).length).toBe(2);
    expect(html).toContain('<div class="table-wrap"><table>');
    expect(slugifyHeading("  Security §2.4!  ")).toBe("security-24");
  });

  it("checks active selections and scopes selectAllContents to the container", () => {
    expect(hasSelection(null)).toBe(false);
    expect(hasSelection({ isCollapsed: true, toString: () => "x" })).toBe(false);
    expect(hasSelection({ isCollapsed: false, toString: () => "   " })).toBe(false);
    expect(hasSelection({ isCollapsed: false, toString: () => "copied text" })).toBe(true);

    let selectedNode = null;
    let cleared = false;
    let added = null;
    const range = { selectNodeContents: (n) => (selectedNode = n) };
    const doc = { createRange: () => range };
    const win = { getSelection: () => ({ removeAllRanges: () => (cleared = true), addRange: (r) => (added = r) }) };
    const container = { tagName: "ARTICLE" };
    selectAllContents(container, doc, win);
    expect(selectedNode).toBe(container);
    expect(cleared).toBe(true);
    expect(added).toBe(range);
    expect(() => selectAllContents(null, doc, win)).not.toThrow();
  });

  it("builds strict mermaid config for dark and light modes with bounded limits", () => {
    const dark = mermaidConfig({ bg: "#18181b", raised: "#202024", fg: "#e4e4e7", muted: "#8b8b93", border: "#333", accent: "#7aa2f7", font: "Inter" }, false);
    const light = mermaidConfig({ bg: "#fafafa", raised: "#ffffff", fg: "#27272a", muted: "#6b6b73", border: "#ddd", accent: "#3b6fd8", font: "Inter" }, true);
    expect(dark.securityLevel).toBe("strict");
    expect(dark.startOnLoad).toBe(false);
    expect(dark.darkMode).toBe(true);
    expect(light.securityLevel).toBe("strict");
    expect(light.darkMode).toBe(false);
    expect(MAX_MERMAID).toBeGreaterThan(0);
    expect(MAX_MERMAID_CHARS).toBeGreaterThan(1000);
  });

  it("parses SVG viewBox and clamps/fits/steps diagram zoom", () => {
    expect(parseViewBox("0 0 2400 1100")).toEqual({ width: 2400, height: 1100 });
    expect(parseViewBox("-8 -8 500, 300")).toEqual({ width: 500, height: 300 });
    expect(parseViewBox("bad")).toBe(null);
    expect(clampDiagramZoom(0.05)).toBe(0.25);
    expect(clampDiagramZoom(9)).toBe(4);
    expect(stepDiagramZoom(1, 1)).toBe(1.25);
    expect(stepDiagramZoom(1, -1)).toBe(0.8);
    expect([stepDiagramZoom(0.15, -1, 0.1), stepDiagramZoom(0.15, 1, 0.1), stepDiagramZoom(0.1, 1, 0.1), stepDiagramZoom(0.1, -1, 0.1)]).toEqual([0.12, 0.19, 0.13, 0.1]);
    expect([fitDiagramZoom(1000, 150), fitDiagramZoom(1000, 150, 0.1), fitDiagramZoom(1000, 20, 0.1)]).toEqual([0.25, 0.15, 0.1]);
    expect(fitDiagramZoom(2000, 800)).toBe(0.4);
    expect(fitDiagramZoom(400, 800)).toBe(1);
  });

  it("sanitizes GitHub API HTML, rewrites images, normalizes ids/mermaid, and strips scripts/svgs", () => {
    const raw = `
      <div class="markdown-heading">
        <h1 class="heading-element">Intro</h1>
        <a id="user-content-intro" class="anchor" href="#intro"><svg class="octicon"><path d="M0 0"/></svg></a>
      </div>
      <div class="markdown-alert markdown-alert-note"><p class="markdown-alert-title"><svg></svg>Note</p><p>Hi</p></div>
      <ul class="contains-task-list"><li class="task-list-item"><input type="checkbox" checked onclick="evil()"> Done</li></ul>
      <p><img src="assets/logo.svg" width="88" onerror="evil()" style="color:red"><a href="javascript:alert(1)">bad</a></p>
      <div class="highlight highlight-source-rust"><pre><span class="pl-k">fn</span> main()</pre></div>
      <pre lang="mermaid"><code>graph TD; A-->B</code></pre>
      <script>alert(1)</script><iframe src="https://evil.test"></iframe>
    `;
    const clean = sanitizeGithubHtml(raw);
    expect(clean).toContain('class="markdown-alert markdown-alert-note"');
    expect(clean).toContain('<input type="checkbox" disabled checked>');
    expect(clean).toContain('data-src="assets/logo.svg"');
    expect(clean).not.toContain(' src="assets/logo.svg"');
    expect(clean).not.toContain("<script");
    expect(clean).not.toContain("<iframe");
    expect(clean).not.toContain("<svg");
    expect(clean).not.toContain("onerror");
    expect(clean).not.toContain("onclick");
    expect(clean).not.toContain("style=");
    expect(clean).not.toContain("javascript:");
    expect(clean).toContain('class="code-block highlight highlight-source-rust" data-lang="rust"');
    expect(clean).toContain('<div class="mermaid-block"><pre><code class="language-mermaid">graph TD; A--&gt;B</code></pre></div>');
  });
});

describe("codeHighlight", () => {
  it("formats validated highlight styles and highlights known languages safely", async () => {
    expect(styleForSpec({ color: "#7aa2f7", fontStyle: "italic", fontWeight: "bold" })).toBe("color:#7aa2f7;font-style:italic;font-weight:bold");
    const html = await highlightCode('const x = "<script>";', "js");
    expect(html).toContain("&lt;script&gt;");
    expect(html).not.toContain("<script>");
    expect(html).toContain("<span style=");
    expect(await highlightCode("plain text", "unknown-lang-xyz")).toBe(null);
    expect(await highlightCode("a".repeat(60_000), "js")).toBe(null);
  });
});

describe("viewer selection CSS", () => {
  const dir = import.meta.dirname;
  it("enables text selection in MarkdownViewer and CsvViewer cells", () => {
    const md = readFileSync(join(dir, "MarkdownViewer.svelte"), "utf8");
    expect(md).toMatch(/user-select:\s*text/);
    expect(md).toMatch(/-webkit-user-select:\s*text/);
    expect(md).toContain("::selection");

    const csv = readFileSync(join(dir, "CsvViewer.svelte"), "utf8");
    expect(csv).toMatch(/\.cell\s*\{[^}]*user-select:\s*text/);
    expect(csv).toMatch(/\.num\s*\{[^}]*user-select:\s*none/);
  });
});
