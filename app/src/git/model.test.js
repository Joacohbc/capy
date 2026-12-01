import { describe, expect, it } from "vitest";
import { changeCount, fileDecorations, hunkAt, sections, splitPath } from "@/git/model.js";

const e = (path, x, y, extra = {}) => ({ path, orig: null, x, y, conflict: false, untracked: false, ...extra });

describe("git sections", () => {
  it("splits entries into merge, staged and changes like VS Code", () => {
    const s = sections([e("b.rs", "M", "M"), e("a.rs", ".", "D"), e("n.txt", ".", "?", { untracked: true }), e("c.rs", "U", "U", { conflict: true }), e("r.rs", "R", ".")]);
    expect(s.merge.map((i) => [i.path, i.letter])).toEqual([["c.rs", "!"]]);
    expect(s.staged.map((i) => [i.path, i.letter])).toEqual([["b.rs", "M"], ["r.rs", "R"]]);
    expect(s.changes.map((i) => [i.path, i.letter])).toEqual([["a.rs", "D"], ["b.rs", "M"], ["n.txt", "U"]]);
    expect(new Set([...s.staged, ...s.changes].map((i) => i.key)).size).toBe(5);
    expect(changeCount({ entries: [1, 2] })).toBe(2);
    expect(changeCount(null)).toBe(0);
  });

  it("splits paths and finds hunks by line", () => {
    expect(splitPath("src/a/b.rs")).toEqual({ name: "b.rs", dir: "src/a" });
    expect(splitPath("x")).toEqual({ name: "x", dir: "" });
    const hunks = [{ new_start: 2, new_lines: 1 }, { new_start: 10, new_lines: 0 }, { new_start: 20, new_lines: 3 }];
    expect(hunkAt(hunks, 1)).toBe(0);
    expect(hunkAt(hunks, 5)).toBe(1);
    expect(hunkAt(hunks, 22)).toBe(2);
    expect(hunkAt(hunks, 99)).toBe(2);
    expect(hunkAt([], 3)).toBe(-1);
  });
});

import { refChips, relativeTime } from "@/git/model.js";

describe("history helpers", () => {
  it("formats relative times", () => {
    expect(relativeTime(1000, 1030)).toBe("ahora");
    expect(relativeTime(0, 7200)).toBe("2 h");
    expect(relativeTime(0, 86400 * 3)).toBe("3 d");
    expect(relativeTime(0, 86400 * 400)).toBe("1 a");
  });

  it("colors changed files and the folders above them", () => {
    const status = { root: "/r", entries: [
      { path: "a/b/new.js", x: "?", y: "?", untracked: true },
      { path: "a/mod.js", x: ".", y: "M" },
      { path: "gone/x.js", x: ".", y: "D" },
    ] };
    const d = fileDecorations(status);
    expect(d.get("/r/a/b/new.js")).toContain("untracked");
    expect(d.get("/r/a/b")).toContain("untracked");
    expect(d.get("/r/a")).toContain("modified");
    expect(d.get("/r/gone")).toContain("modified");
    expect(fileDecorations(null).size).toBe(0);
  });

  it("turns decorations into chips", () => {
    expect(refChips(["HEAD -> main", "origin/main", "tag: v1", "dev"])).toEqual([
      { label: "main", kind: "head" }, { label: "origin/main", kind: "remote" }, { label: "v1", kind: "tag" }, { label: "dev", kind: "branch" },
    ]);
  });
});
