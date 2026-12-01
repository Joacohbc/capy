import { describe, expect, it } from "vitest";
import { flattenResults, segments } from "@/search/results.js";

describe("search results", () => {
  const files = [
    { path: "/a", matches: [{ line: 1, text: "x", ranges: [] }, { line: 2, text: "y", ranges: [] }] },
    { path: "/b", matches: [{ line: 9, text: "z", ranges: [] }] },
  ];

  it("flattens with collapsed files", () => {
    expect(flattenResults(files, new Set()).map((r) => r.key)).toEqual(["/a", "/a:1", "/a:2", "/b", "/b:9"]);
    expect(flattenResults(files, new Set(["/a"])).map((r) => r.key)).toEqual(["/a", "/b", "/b:9"]);
  });

  it("segments highlight ranges", () => {
    expect(segments("let foo = foo()", [[4, 7], [10, 13]])).toEqual([
      { text: "let ", hit: false }, { text: "foo", hit: true }, { text: " = ", hit: false }, { text: "foo", hit: true }, { text: "()", hit: false },
    ]);
    expect(segments("año foo", [[4, 7]])[1]).toEqual({ text: "foo", hit: true });
  });
});
