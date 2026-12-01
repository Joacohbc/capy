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
  it("escapes raw html and unsafe links", () => {
    const html = renderMarkdown('# T\n\n<img src=x onerror="alert(1)">\n\n[a](javascript:alert(1)) [b](https://x.dev) ![i](./pic.png)');
    expect(html).toContain("<h1>T</h1>");
    expect(html).not.toContain("<img src=x");
    expect(html).toContain("&lt;img");
    expect(html).not.toContain("javascript:");
    expect(html).toContain('<a href="https://x.dev">b</a>');
    expect(html).toContain('<img data-src="./pic.png" alt="i">');
  });

  it("resolves relative paths", () => {
    expect(resolveRelative("/r/docs/a.md", "../img/x.png")).toBe("/r/img/x.png");
    expect(resolveRelative("/r/a.md", "b.md#sec")).toBe("/r/b.md");
    expect(resolveRelative("/r/a.md", "https://x")).toBe(null);
    expect(resolveRelative("/r/a.md", "#top")).toBe(null);
  });
});
