import { describe, expect, it } from "vitest";
import { binaryViewer, viewerFor } from "@/viewers/kinds.js";
import { columnWidths, detectDelimiter, parseDelimited } from "@/viewers/csv.js";
import { renderMarkdown, resolveRelative } from "@/viewers/markdown.js";

describe("viewerFor", () => {
  it("maps extensions to viewers", () => {
    expect(viewerFor("/a/Logo.SVG")).toBe("image");
    expect(viewerFor("/a/doc.pdf")).toBe("pdf");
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
  it("strips handlers from raw html and drops unsafe links", () => {
    const html = renderMarkdown('# T\n\n<img src=x onerror="alert(1)">\n\n[a](javascript:alert(1)) [b](https://x.dev) ![i](./pic.png)');
    expect(html).toContain("<h1>T</h1>");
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
});
