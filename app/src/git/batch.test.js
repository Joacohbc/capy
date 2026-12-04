import { describe, expect, it } from "vitest";
import { buildCompareTree, compareFileKey, flattenCompareTree, nextBatchRange } from "@/git/batch.js";

const f = (path, status = "M", orig = null) => ({ path, status, orig, additions: 1, deletions: 0 });

describe("batch diff helpers", () => {
  it("computes progressive batch ranges", () => {
    expect(nextBatchRange(0, 0, 6)).toBeNull();
    expect(nextBatchRange(15, 0, 6)).toEqual({ start: 0, end: 6 });
    expect(nextBatchRange(15, 6, 6)).toEqual({ start: 6, end: 12 });
    expect(nextBatchRange(15, 12, 6)).toEqual({ start: 12, end: 15 });
    expect(nextBatchRange(15, 15, 6)).toBeNull();
  });

  it("builds a compact folder tree with folders first and preserves file indices", () => {
    const files = [
      f("README.md", "M"),
      f("crates/capy-core/src/git.rs", "M"),
      f("crates/capy-core/src/gh.rs", "A"),
      f("app/src/git/CompareView.svelte", "A"),
    ];
    const tree = buildCompareTree(files);
    // Compact single-child folders: app/src/git and crates/capy-core/src come before README.md.
    expect(tree.map((n) => [n.kind, n.name, n.count ?? null])).toEqual([
      ["dir", "app/src/git", 1],
      ["dir", "crates/capy-core/src", 2],
      ["file", "README.md", null],
    ]);

    const rows = flattenCompareTree(tree);
    expect(rows.map((r) => [r.kind, r.name, r.depth, r.index ?? null])).toEqual([
      ["dir", "app/src/git", 0, null],
      ["file", "CompareView.svelte", 1, 3],
      ["dir", "crates/capy-core/src", 0, null],
      ["file", "gh.rs", 1, 2],
      ["file", "git.rs", 1, 1],
      ["file", "README.md", 0, 0],
    ]);

    const collapsed = flattenCompareTree(tree, new Set(["crates/capy-core/src"]));
    expect(collapsed.some((r) => r.name === "git.rs")).toBe(false);
    expect(collapsed.some((r) => r.name === "crates/capy-core/src" && r.collapsed)).toBe(true);
  });

  it("filters tree by path substring and builds stable keys", () => {
    const files = [f("src/a.js"), f("docs/guide.md")];
    const filtered = flattenCompareTree(buildCompareTree(files, "guide"));
    expect(filtered.map((r) => r.name)).toEqual(["docs", "guide.md"]);
    expect(filtered[1].index).toBe(1);
    expect(compareFileKey(f("new.txt", "R", "old.txt"))).toBe("R:old.txt:new.txt");
  });
});
