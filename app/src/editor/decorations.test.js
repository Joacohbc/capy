import { describe, expect, it } from "vitest";
import { EditorState, Text } from "@codemirror/state";
import { LanguageDescription, ensureSyntaxTree } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { Chunk } from "@codemirror/merge";
import { bracketsIn, changeMarkers, detectIndentWidth, gitChanges, indentSegments, linesIn, treeBrackets, sameGitBase, scanBrackets, setGitBase } from "@/editor/decorations.js";

const lines = (...l) => Text.of(l);
const markers = (base, doc) => changeMarkers(Chunk.build(base, doc), base, doc);

describe("git change markers", () => {
  const base = lines("a", "b", "c", "d");

  it("marks nothing when the buffer equals the base", () => {
    expect(markers(base, lines("a", "b", "c", "d"))).toEqual([]);
  });

  it("marks inserted lines as added", () => {
    expect(markers(base, lines("a", "b", "x", "y", "c", "d"))).toEqual([{ line: 3, kind: "added" }, { line: 4, kind: "added" }]);
  });

  it("marks edited lines as modified", () => {
    expect(markers(base, lines("a", "B", "c", "d"))).toEqual([{ line: 2, kind: "modified" }]);
  });

  it("marks a removal above the following line", () => {
    expect(markers(base, lines("a", "d"))).toEqual([{ line: 2, kind: "deleted" }]);
  });

  it("marks a removal at the end below the last line", () => {
    expect(markers(base, lines("a", "b"))).toEqual([{ line: 2, kind: "deletedBelow" }]);
  });

  it("marks only the new lines when appending at the end", () => {
    expect(markers(base, lines("a", "b", "c", "d", "e"))).toEqual([{ line: 5, kind: "added" }]);
  });

  it("marks two removals around a kept blank line as deletions, not a modification", () => {
    const before = lines("a", "", "f() {", "  x", "}", "", "const V = 1;", "", "z");
    const found = markers(before, lines("a", "", "z"));
    expect(found.length).toBeGreaterThan(0);
    expect(found.every((m) => m.kind === "deleted")).toBe(true);
  });

  it("marks a replaced line followed by a new one as modified", () => {
    expect(markers(base, lines("a", "B", "new", "c", "d"))).toEqual([{ line: 2, kind: "modified" }, { line: 3, kind: "modified" }]);
  });

  it("marks an insertion between kept lines inside a chunk as added", () => {
    expect(markers(base, lines("a", "x", "b", "y", "c", "d"))).toEqual([{ line: 2, kind: "added" }, { line: 4, kind: "added" }]);
  });

  it("marks every line as added when the base file was empty", () => {
    expect(markers(lines(""), lines("x", "y"))).toEqual([{ line: 1, kind: "added" }, { line: 2, kind: "added" }]);
  });

  it("keeps markers in step with edits after the base is set", () => {
    let state = EditorState.create({ doc: "a\nb\nc", extensions: gitChanges(true) });
    state = state.update({ effects: setGitBase.of("a\nb\nc") }).state;
    state = state.update({ changes: { from: 1, insert: "\nnew" } }).state;
    expect(sameGitBase(state, "a\nb\nc")).toBe(true);
    expect(sameGitBase(state, "other")).toBe(false);
    state = state.update({ effects: setGitBase.of(null) }).state;
    expect(sameGitBase(state, null)).toBe(true);
  });
});

describe("indent segments", () => {
  it("lists each line once when a long line is split into several visible ranges", () => {
    const doc = Text.of(["    a".padEnd(50, "x"), "        b"]);
    expect(linesIn(doc, [{ from: 0, to: 10 }, { from: 20, to: 60 }])).toEqual([0, 51]);
  });

  it("detects the indent width the file uses", () => {
    expect(detectIndentWidth(lines("a {", "  b {", "    c", "  }", "}"), 4)).toBe(2);
    expect(detectIndentWidth(lines("a:", "    b", "        c", " * doc"), 2)).toBe(4);
    expect(detectIndentWidth(lines("a", "\tb", "\t\tc"), 4)).toBe(4);
  });

  it("splits a 2-space file into 2-column levels", () => {
    expect(indentSegments("    x", 2, 4)).toEqual([{ from: 0, to: 2, level: 0 }, { from: 2, to: 4, level: 1 }]);
  });

  it("splits leading spaces into tab-size units", () => {
    expect(indentSegments("        x", 4)).toEqual([{ from: 0, to: 4, level: 0 }, { from: 4, to: 8, level: 1 }]);
  });

  it("counts each tab as one level and ignores a partial unit", () => {
    expect(indentSegments("\t\t  x", 4)).toEqual([{ from: 0, to: 1, level: 0 }, { from: 1, to: 2, level: 1 }]);
  });

  it("skips blank and whitespace-only lines", () => {
    expect(indentSegments("", 4)).toEqual([]);
    expect(indentSegments("        ", 4)).toEqual([]);
  });
});

/** A state keeps the tree it was created with, which is only a part on a busy machine: the next one has it whole. */
function parsedState(doc, extensions) {
  const created = EditorState.create({ doc, extensions });
  ensureSyntaxTree(created, doc.length, 5000);
  return created.update({}).state;
}

describe("bracket depths", () => {
  it("nests brackets and flags unmatched closers", () => {
    expect(scanBrackets("f([{}]))", 0, 8).map((b) => b.depth)).toEqual([0, 1, 2, 2, 1, 0, -1]);
  });

  it("keeps the depth reached before the requested range", () => {
    expect(scanBrackets("((x))", 2, 5)).toEqual([{ pos: 3, depth: 1 }, { pos: 4, depth: 0 }]);
  });

  it("skips brackets the caller excludes", () => {
    expect(scanBrackets("(\"(\")", 0, 5, (pos) => pos === 2).map((b) => b.depth)).toEqual([0, 0]);
  });

  it("ignores brackets inside strings using the syntax tree", async () => {
    const js = await LanguageDescription.matchFilename(languages, "a.js").load();
    const doc = 'f(a[0], "(", { b: [1] })';
    const state = parsedState(doc, js);
    const found = bracketsIn(state, [{ from: 0, to: doc.length }]).map(({ pos, depth }) => `${doc[pos]}${depth}`);
    expect(found).toEqual(["(0", "[1", "]1", "{1", "[2", "]2", "}1", ")0"]);
  });

  it("starts a visible range at the depth reached before it", async () => {
    const js = await LanguageDescription.matchFilename(languages, "a.js").load();
    const doc = "f([1, {a: [2]}])";
    const state = parsedState(doc, js);
    const from = doc.indexOf("{");
    const found = bracketsIn(state, [{ from, to: doc.length }]).map(({ pos, depth }) => `${doc[pos]}${depth}`);
    expect(found).toEqual(["{2", "[3", "]3", "}2", "]1", ")0"]);
  });

  it("keeps a viewport near the end of a large file cheap", async () => {
    const js = await LanguageDescription.matchFilename(languages, "a.js").load();
    const doc = `const rows = [\n${Array.from({ length: 20000 }, (_, i) => `  [${i}, { v: [${i}] }],`).join("\n")}\n];\n`;
    const state = EditorState.create({ doc, extensions: js });
    const tree = ensureSyntaxTree(state, doc.length, 60000);
    const from = doc.length - 3000;
    const start = performance.now();
    const found = treeBrackets(tree, from, doc.length);
    expect(performance.now() - start).toBeLessThan(100);
    expect(found.at(-1).depth).toBe(0);
  });
});
