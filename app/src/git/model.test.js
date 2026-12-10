import { describe, expect, it } from "vitest";
import { changeCount, checkSummary, createGitModel, fileDiffState, compareLabel, dateTime, dateTimeAgo, compareOverview, prCompareModel, ensurePrCommits, overviewLine, overviewMarks, splitRatio, syncCompareRoot, treeWidth, isLocalRef, isPinnedCompare, LOCAL_REF, orderCompareCommits, compareTotals, defaultCompareBase, fileDecorations, groupReposWithWorktrees, hunkAt, pickActiveRepo, repoForDir, repoLabel, shownRepo, sameDiffPanel, sections, shortRef, splitPath, statusForFile, totalChangeCount } from "@/git/model.js";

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

  it("handles multi-repo helpers, nested statusForFile and combined decorations", () => {
    const outer = { root: "/ws", branch: "main", entries: [e("top.js", ".", "M")] };
    const inner = { root: "/ws/services/api", branch: "feat", entries: [e("src/a.js", "?", "?", { untracked: true }), e("src/b.js", ".", "M")] };
    const wt = { root: "/other/capy-wt", branch: "wt", entries: [] };

    expect(repoLabel("/ws/services/api", "/ws")).toBe("services/api");
    expect(repoLabel("/ws", "/ws")).toBe("ws");
    expect(repoLabel("/other/capy-wt", "/ws")).toBe("capy-wt");

    expect(pickActiveRepo([outer, inner], "/ws/services/api")).toBe(inner);
    expect(pickActiveRepo([outer, inner], "/missing")).toBe(outer);
    expect(pickActiveRepo([], "/ws")).toBeNull();

    expect(statusForFile([outer, inner], "/ws/services/api/src/a.js")).toBe(inner);
    expect(statusForFile([outer, inner], "/ws/top.js")).toBe(outer);
    expect(statusForFile([outer, inner], "/elsewhere/x.js")).toBeNull();

    expect(totalChangeCount([outer, inner, wt])).toBe(3);

    const d = fileDecorations([outer, inner]);
    expect(d.get("/ws/top.js")).toContain("modified");
    expect(d.get("/ws/services/api/src/a.js")).toContain("untracked");
    expect(d.get("/ws/services/api")).toContain("modified");
  });

  it("groups added and available worktrees under their parent repository", () => {
    const fe = { root: "/ws/frontend", branch: "main", worktree: false, entries: [] };
    const feWt = { root: "/ws/wt/fe-ui", branch: "feat/ui", worktree: true, entries: [] };
    const api = { root: "/ws/api", branch: "main", worktree: false, entries: [] };
    const worktreesByRoot = {
      "/ws/frontend": [
        { path: "/ws/frontend", branch: "main", bare: false, detached: false, main: true },
        { path: "/ws/wt/fe-ui", branch: "feat/ui", bare: false, detached: false, main: false },
      ],
      "/ws/api": [
        { path: "/ws/api", branch: "main", bare: false, detached: false, main: true },
        { path: "/tmp/api-auth", branch: "feat/auth", bare: false, detached: false, main: false },
      ],
    };

    const groups = groupReposWithWorktrees([fe, api, feWt], worktreesByRoot);
    expect(groups.map((g) => g.status.root)).toEqual(["/ws/frontend", "/ws/api"]);
    expect(groups[0].children).toEqual([
      { kind: "added", status: feWt, wt: worktreesByRoot["/ws/frontend"][1] },
    ]);
    expect(groups[1].children).toEqual([
      { kind: "available", wt: worktreesByRoot["/ws/api"][1] },
    ]);

    const orphan = groupReposWithWorktrees([feWt], { "/ws/wt/fe-ui": worktreesByRoot["/ws/frontend"] });
    expect(orphan).toHaveLength(1);
    expect(orphan[0].status.root).toBe("/ws/wt/fe-ui");
    expect(orphan[0].children.map((c) => c.wt.path)).toEqual(["/ws/frontend"]);
  });

  it("formats compare refs, totals, defaults and matches diff panels", () => {
    const sha = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2";
    expect(shortRef(sha)).toBe("a1b2c3d");
    expect(shortRef("main")).toBe("main");
    expect(shortRef(LOCAL_REF)).toBe("local");
    expect(isLocalRef(LOCAL_REF)).toBe(true);
    expect(isLocalRef("local")).toBe(false);
    expect(compareLabel("main", "feat/ui", true)).toBe("main … feat/ui");
    expect(compareLabel("main", LOCAL_REF, true)).toBe("main … local");
    expect(compareLabel(LOCAL_REF, "main", true)).toBe("local ↔ main");
    expect(compareLabel(sha, "HEAD", false)).toBe("a1b2c3d ↔ HEAD");

    expect(compareTotals([{ additions: 3, deletions: 1 }, { additions: null, deletions: null }, { additions: 2, deletions: 4 }]))
      .toEqual({ additions: 5, deletions: 5 });

    expect(defaultCompareBase(["feat", "main", "origin/main"], "feat")).toBe("main");
    expect(defaultCompareBase(["main", "origin/main", "feat"], "main")).toBe("origin/main");
    expect(defaultCompareBase([], "main")).toBe("HEAD~1");

    expect(isPinnedCompare(sha, sha.replace("a", "b"))).toBe(true);
    expect(isPinnedCompare(sha, "main")).toBe(false);
    expect(isPinnedCompare(sha, LOCAL_REF)).toBe(false);
    expect(isPinnedCompare("a1b2c3d", sha)).toBe(false);

    const older = { hash: "o", time: 100 };
    const newer = { hash: "n", time: 200 };
    expect(orderCompareCommits(newer, older)).toEqual([older, newer]);
    expect(orderCompareCommits(older, newer)).toEqual([older, newer]);

    const panel = { kind: "diff", state: { root: "/repo-a", path: "a.rs", baseRef: "main", headRef: "feat", threeDot: true } };
    expect(sameDiffPanel(panel, { root: "/repo-a", path: "a.rs", baseRef: "main", headRef: "feat", threeDot: true })).toBe(true);
    expect(sameDiffPanel(panel, { root: "/repo-b", path: "a.rs", baseRef: "main", headRef: "feat", threeDot: true })).toBe(false);
    expect(sameDiffPanel(panel, { root: "/repo-a", path: "a.rs", baseRef: "main", headRef: "feat", threeDot: false })).toBe(false);
    expect(sameDiffPanel(panel, { root: "/repo-a", path: "a.rs", baseRef: "main", headRef: "feat", threeDot: true, prNumber: 7 })).toBe(false);
  });
});

describe("ensurePrCommits", () => {
  it("asks the backend to fetch the PR commits with git before comparing them", async () => {
    const calls = [];
    const invoke = async (cmd, args) => calls.push([cmd, args]);
    await ensurePrCommits(invoke, { root: "/r", number: 7, url: "https://github.com/o/r/pull/7", baseOid: "b", headOid: "h", host: null });
    expect(calls).toEqual([["gh_pr_fetch", { root: "/r", number: 7, url: "https://github.com/o/r/pull/7", baseOid: "b", headOid: "h", host: null }]]);
  });

  it("rejects a PR without base or head commits instead of calling the backend", async () => {
    const invoke = async () => { throw new Error("should not be called"); };
    await expect(ensurePrCommits(invoke, { root: "/r", number: 7, baseOid: "", headOid: "h" })).rejects.toThrow("PR #7");
  });
});

describe("diff overview ruler", () => {
  const chunks = [
    { fromA: 10, linesA: 2, fromB: 10, linesB: 3 },
    { fromA: 51, linesA: 5, fromB: 52, linesB: 0 },
    { fromA: 90, linesA: 0, fromB: 86, linesB: 10 },
  ];

  it("places removed lines on the original's scale and added lines on the modified's, side by side", () => {
    expect(overviewMarks(chunks, { totalA: 100, totalB: 200 })).toEqual([
      { lane: "a", top: 9, height: 2 },
      { lane: "b", top: 4.5, height: 1.5 },
      { lane: "a", top: 50, height: 5 },
      { lane: "b", top: 42.5, height: 5 },
    ]);
  });

  it("puts removed lines where they were removed in the modified file when inline", () => {
    expect(overviewMarks(chunks, { totalA: 100, totalB: 200, inline: true }).filter((m) => m.lane === "a")).toEqual([
      { lane: "a", top: 4.5, height: 0 },
      { lane: "a", top: 25.5, height: 0 },
    ]);
  });

  it("maps a click on the ruler to a line inside the file", () => {
    expect(overviewLine(0, 200)).toBe(1);
    expect(overviewLine(0.5, 200)).toBe(101);
    expect(overviewLine(1, 200)).toBe(200);
    expect(overviewLine(1.4, 200)).toBe(200);
    expect(overviewLine(0.5, 0)).toBe(1);
  });
});

describe("diff split ratio", () => {
  it("follows the pointer and keeps both sides usable", () => {
    expect(splitRatio(300, 1000)).toBe(0.3);
    expect(splitRatio(20, 1000)).toBe(0.15);
    expect(splitRatio(990, 1000)).toBe(0.85);
    expect(splitRatio(10, 0)).toBe(0.5);
  });
});

describe("diff tree width", () => {
  it("follows the pointer between a minimum and 70% of the panel", () => {
    expect(treeWidth(300, 1000)).toBe(300);
    expect(treeWidth(50, 1000)).toBe(140);
    expect(treeWidth(900, 1000)).toBe(700);
    expect(treeWidth(300, 100)).toBe(140);
  });
});

describe("compare overview", () => {
  const summary = {
    files: [
      { path: "src/a.js", status: "M", additions: 10, deletions: 2 },
      { path: "src/b.js", status: "A", additions: 5, deletions: 0 },
      { path: "README.md", status: "D", additions: 0, deletions: 30 },
      { path: "src/lib/c.js", status: "R", orig: "c.js", additions: 1, deletions: 1 },
      { path: "src/lib/d.bin", status: "C", additions: null, deletions: null },
      { path: "src/e.js", status: "T", additions: 1, deletions: 0 },
    ],
    log: [
      { author: "ana", time: 30 },
      { author: "bo", time: 50 },
      { author: "ana", time: 10 },
    ],
  };

  it("counts files per status, folding copies into added and type changes into modified", () => {
    expect(compareOverview(summary).byStatus).toEqual({ A: 2, M: 2, D: 1, R: 1 });
  });

  it("ranks authors by commits and folders by changed lines", () => {
    const o = compareOverview(summary, 2);
    expect(o.authors).toEqual([{ name: "ana", commits: 2, last: 30 }, { name: "bo", commits: 1, last: 50 }]);
    expect(o.dirs).toEqual([{ dir: "", files: 1, lines: 30 }, { dir: "src", files: 3, lines: 18 }]);
  });

  it("handles an empty or missing summary", () => {
    expect(compareOverview(null)).toEqual({ byStatus: { A: 0, M: 0, D: 0, R: 0 }, authors: [], dirs: [] });
  });
});

describe("prCompareModel", () => {
  it("compares a PR's exact commits in merge-base mode and keeps its context", () => {
    const pr = { number: 7, title: "Add x", url: "https://github.com/o/r/pull/7", baseRefName: "main", headRefName: "feat", baseRefOid: "b1", headRefOid: "h1", author: { login: "me" } };
    expect(prCompareModel(pr)).toEqual({
      base: "b1",
      head: "h1",
      threeDot: true,
      pr: { number: 7, title: "Add x", url: "https://github.com/o/r/pull/7", baseRefName: "main", headRefName: "feat", baseRefOid: "b1", headRefOid: "h1" },
    });
  });

  it("falls back to branch names when gh returns no commit ids", () => {
    const m = prCompareModel({ number: 1, baseRefName: "main", headRefName: "feat" });
    expect([m.base, m.head]).toEqual(["main", "feat"]);
  });
});

describe("checkSummary", () => {
  it("counts checks and lists failures and running ones first", () => {
    const s = checkSummary([
      { name: "lint", state: "success" },
      { name: "test", state: "pending" },
      { name: "build", state: "failure" },
      { name: "deploy", state: "skipped" },
      { name: "odd", state: "weird" },
    ]);
    expect(s.counts).toEqual({ failure: 1, pending: 1, success: 1, neutral: 1, skipped: 1 });
    expect(s.sorted.map((c) => c.name)).toEqual(["build", "test", "lint", "odd", "deploy"]);
    expect(s.running).toBe(true);
    expect(checkSummary(null)).toEqual({ counts: { failure: 0, pending: 0, success: 0, neutral: 0, skipped: 0 }, sorted: [], running: false });
  });
});

describe("dateTime", () => {
  const now = Date.UTC(2026, 11, 4, 15, 0) / 1000;

  it("shows day, month and 24h time, adding the year only for other years", () => {
    expect(dateTime(Date.UTC(2026, 11, 4, 12, 2) / 1000, { locale: "en", now, timeZone: "UTC" })).toBe("Dec 4, 12:02");
    expect(dateTime(Date.UTC(2025, 0, 9, 8, 5) / 1000, { locale: "en", now, timeZone: "UTC" })).toBe("Jan 9, 2025, 08:05");
    expect(dateTime(NaN)).toBe("");
  });

  it("pairs the absolute time with how long ago", () => {
    const text = dateTimeAgo(now - 7200, now);
    expect(text).toMatch(/ · 2 h$/);
    expect(dateTimeAgo(undefined)).toBe("");
  });
});

describe("fileDiffState", () => {
  it("opens one file of a comparison with the same refs and mode", () => {
    const multi = { root: "/r", multi: true, baseRef: "main", headRef: "feat", threeDot: false };
    expect(fileDiffState(multi, { path: "a/b.js", orig: "a/old.js" })).toEqual({ root: "/r", path: "a/b.js", orig: "a/old.js", baseRef: "main", headRef: "feat", threeDot: false });
  });

  it("keeps the PR context so the file diff can fetch its commits", () => {
    const multi = { root: "/r", multi: true, baseRef: "b1", headRef: "h1", threeDot: false, prNumber: 7, prUrl: "u" };
    expect(fileDiffState(multi, { path: "x.rs" })).toEqual({ root: "/r", path: "x.rs", orig: null, baseRef: "b1", headRef: "h1", threeDot: true, prNumber: 7, prUrl: "u" });
  });
});

describe("createGitModel & syncCompareRoot", () => {
  it("creates independent git models and resets compare refs only when switching repo roots", () => {
    const a = createGitModel();
    const b = createGitModel();
    a.compare.base = "main";
    a.compare.head = "fix/branch";
    expect(b.compare.head).toBe("");

    // First root binds without wiping pre-filled refs (e.g. opened from PRs or History).
    expect(syncCompareRoot(a.compare, "/repo/a/")).toBe(false);
    expect(a.compare.root).toBe("/repo/a");
    expect(a.compare.head).toBe("fix/branch");

    // Same root (even with trailing slash) is a no-op.
    a.compare.root = "/repo/a/";
    expect(syncCompareRoot(a.compare, "/repo/a")).toBe(false);
    expect(a.compare.root).toBe("/repo/a");
    expect(a.compare.head).toBe("fix/branch");

    // Switching to another repo resets stale refs and PR context.
    a.compare.pr = { number: 3 };
    a.compare.threeDot = false;
    expect(syncCompareRoot(a.compare, "/repo/b")).toBe(true);
    expect(a.compare).toEqual({ root: "/repo/b", base: "", head: "", threeDot: true, pr: null });
  });
});

describe("Changes following the focused terminal", () => {
  const outer = { root: "/ws" };
  const inner = { root: "/ws/services/api" };
  const other = { root: "/tmp/scratch" };
  const all = [outer, inner, other];

  it("finds the deepest repository holding a folder, the root itself included", () => {
    expect(repoForDir(all, "/ws/services/api/src")).toBe(inner);
    expect(repoForDir(all, "/ws/services/api")).toBe(inner);
    expect(repoForDir(all, "/ws/services/api/")).toBe(inner);
    expect(repoForDir(all, "/ws/services")).toBe(outer);
    expect(repoForDir(all, "/home/u")).toBeNull();
    expect(repoForDir(all, null)).toBeNull();
  });

  it("shows the terminal's repository, else the Space's choice with a hint", () => {
    expect(shownRepo(all, { follow: "space", terminalDir: "/tmp/scratch", preferredRoot: "/ws" })).toEqual({ status: outer, following: false, outside: false });
    expect(shownRepo(all, { follow: "terminal", terminalDir: "/tmp/scratch/x", preferredRoot: "/ws" })).toEqual({ status: other, following: true, outside: false });
    expect(shownRepo(all, { follow: "terminal", terminalDir: "/home/u", preferredRoot: "/ws/services/api" })).toEqual({ status: inner, following: false, outside: true });
    expect(shownRepo(all, { follow: "terminal", terminalDir: null, preferredRoot: "/ws" })).toEqual({ status: outer, following: false, outside: false });
    expect(shownRepo([], { follow: "terminal", terminalDir: "/ws" }).status).toBeNull();
  });
});
