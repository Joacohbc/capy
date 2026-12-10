// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { previewFor, viewerFor } from "@/viewers/kinds.js";
import { PREVIEW_CSP, previewDocument } from "@/viewers/html.js";
import { MAX_JSON_ROWS, errorOffset, expandedTo, flatten, formatJson, initialExpanded, parseJson, prefersJsonViewer, scalarText } from "@/viewers/json.js";

describe("previewFor", () => {
  it("keeps HTML and JSON in the editor but offers their viewer as preview", () => {
    expect(viewerFor("/a/index.html")).toBe(null);
    expect(viewerFor("/a/package.json")).toBe(null);
    expect(previewFor("/a/index.HTML")).toBe("html");
    expect(previewFor("/a/page.htm")).toBe("html");
    expect(previewFor("/a/package.json")).toBe("json");
    expect(previewFor("/a/README.md")).toBe("markdown");
    expect(previewFor("/a/main.rs")).toBe(null);
  });
});

describe("html preview", () => {
  const parse = (html) => new DOMParser().parseFromString(html, "text/html");

  it("puts our CSP and base target first and drops the file's own", () => {
    const doc = parse(previewDocument('<!doctype html><html><head><meta http-equiv="Content-Security-Policy" content="default-src *"><base href="https://x/" target="_self"><title>t</title></head><body>hi</body></html>'));
    const [first, second] = doc.head.children;
    expect(first.getAttribute("http-equiv")).toBe("Content-Security-Policy");
    expect(first.getAttribute("content")).toBe(PREVIEW_CSP);
    expect(second.tagName).toBe("BASE");
    expect(second.getAttribute("target")).toBe("_blank");
    expect(doc.querySelectorAll("meta[http-equiv]")).toHaveLength(1);
    expect(doc.querySelectorAll("base")).toHaveLength(1);
    expect(doc.body.textContent).toBe("hi");
  });

  it("blocks the network and keeps every sandbox capability off", () => {
    expect(PREVIEW_CSP).toMatch(/default-src 'none'/);
    expect(PREVIEW_CSP).not.toMatch(/script-src|https?:|\*/);
    const component = readFileSync(join(import.meta.dirname, "HtmlViewer.svelte"), "utf8");
    expect(component).toMatch(/<iframe[^>]*\ssandbox=""/);
    expect(component).not.toMatch(/allow-(scripts|same-origin|popups|forms)/);
  });

  it("removes refresh however it is spelled, so the preview cannot navigate away", () => {
    for (const evil of [
      '<meta http-equiv="refresh" content="0;url=https://example.com">',
      '<meta http-equiv="&#114;efresh" content="0;url=https://example.com/">',
      '<meta content="0;url=https://example.com/?a>b" http-equiv="refresh">',
      "<META HTTP-EQUIV=Refresh CONTENT=1>",
    ]) {
      const doc = parse(previewDocument(`${evil}<p>x</p>`));
      expect([...doc.querySelectorAll("meta[http-equiv]")].map((m) => m.getAttribute("http-equiv"))).toEqual(["Content-Security-Policy"]);
      expect(doc.querySelector("p").textContent).toBe("x");
    }
  });

  it("drops link targets and prefetch links so clicks never navigate the frame", () => {
    const doc = parse(previewDocument('<link rel="dns-prefetch" href="//x"><a href="https://x" target="_self">a</a><form formtarget="_self"></form><svg><a target="_top"></a></svg>'));
    expect(doc.querySelectorAll("[target]:not(base), [formtarget], link")).toHaveLength(0);
    expect(parse(previewDocument(null)).querySelector("base")).not.toBeNull();
  });
});

describe("json viewer", () => {
  it("parses valid JSON and locates the first error", () => {
    expect(parseJson('{"a":1}').value).toEqual({ a: 1 });
    const { error } = parseJson('{\n  "a": 1,\n  "b": tru\n}');
    expect(error).toMatchObject({ line: 3, col: 8 });
    expect(errorOffset('{"a":1,}')).toBe(7);
    expect(errorOffset("[1, 2")).toBe(5);
    expect(errorOffset('"\\x"')).toBe(2);
    expect(errorOffset("1 2")).toBe(2);
    expect(errorOffset("")).toBe(0);
    const deep = "[".repeat(200_000);
    expect(errorOffset(deep)).toBeNull();
    expect(parseJson(deep).error).not.toHaveProperty("line");
  });

  it("shows only open containers, depth first", () => {
    const value = { a: { b: [1, "x"] }, c: null };
    const closed = flatten(value, initialExpanded());
    expect(closed.rows.map((r) => [r.path, r.depth, r.kind, r.size ?? null])).toEqual([
      ["$", 0, "object", 2],
      ['$."a"', 1, "object", 1],
      ['$."c"', 1, "null", null],
    ]);
    const open = flatten(value, expandedTo(value, 10));
    expect(open.rows.map((r) => r.path)).toEqual(["$", '$."a"', '$."a"."b"', '$."a"."b"[0]', '$."a"."b"[1]', '$."c"']);
    expect(scalarText(open.rows[4])).toBe('"x"');
    expect(scalarText(open.rows[5])).toBe("null");
  });

  it("caps the rows of a huge document", () => {
    const big = Array.from({ length: MAX_JSON_ROWS * 2 }, (_, i) => i);
    const { rows, truncated } = flatten(big, initialExpanded());
    expect(rows).toHaveLength(MAX_JSON_ROWS);
    expect(truncated).toBe(true);
    expect(expandedTo({ a: { b: { c: {} } } }, 1)).toEqual(new Set(["$", '$."a"']));
    const many = Array.from({ length: 50 }, () => ({ x: {} }));
    expect(expandedTo(many, 10, 7).size).toBe(7);
  });

  it("formats with two spaces", () => {
    expect(formatJson({ a: [1] })).toBe('{\n  "a": [\n    1\n  ]\n}');
  });

  it("sends large or minified .json files to the viewer", () => {
    const minified = JSON.stringify({ items: Array.from({ length: 200 }, (_, i) => i) });
    expect(prefersJsonViewer("/a/data.json", minified)).toBe(true);
    expect(prefersJsonViewer("/a/package.json", '{\n  "name": "x"\n}')).toBe(false);
    expect(prefersJsonViewer("/a/tiny.json", "{}")).toBe(false);
    expect(prefersJsonViewer("/a/big.json", "{\n}", 300 * 1024)).toBe(true);
    expect(prefersJsonViewer("/a/data.js", minified)).toBe(false);
  });
});
