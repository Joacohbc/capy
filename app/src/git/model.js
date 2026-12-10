// Groups `git status` entries into VS Code's SCM sections.

import { getLang, t } from "@/lib/i18n.js";

const COLORS = {
  M: "var(--git-modified, #e2c08d)",
  T: "var(--git-modified, #e2c08d)",
  A: "var(--git-added, #73c991)",
  R: "var(--git-added, #73c991)",
  C: "var(--git-added, #73c991)",
  D: "var(--git-deleted, #c74e39)",
  U: "var(--git-untracked, #73c991)",
  "!": "var(--git-conflict, #e4676b)",
};

const item = (entry, letter, staged) => ({ key: `${staged ? "s" : "w"}:${entry.path}`, entry, path: entry.path, letter, color: COLORS[letter] ?? "var(--fg-muted)", staged });

export function sections(entries) {
  const merge = [];
  const staged = [];
  const changes = [];
  for (const e of entries) {
    if (e.conflict) { merge.push(item(e, "!", false)); continue; }
    if (e.untracked) { changes.push(item(e, "U", false)); continue; }
    if (e.x !== ".") staged.push(item(e, e.x, true));
    if (e.y !== ".") changes.push(item(e, e.y, false));
  }
  const byPath = (a, b) => a.path.localeCompare(b.path);
  return { merge: merge.sort(byPath), staged: staged.sort(byPath), changes: changes.sort(byPath) };
}

export const changeCount = (status) => status?.entries.length ?? 0;

export const totalChangeCount = (statuses) => (Array.isArray(statuses) ? statuses.reduce((sum, s) => sum + changeCount(s), 0) : changeCount(statuses));

/**
 * Groups space repositories with their linked worktrees (both already added and available to add).
 * Linked worktrees whose main repository is also in `statuses` appear indented under their parent.
 */
export function groupReposWithWorktrees(statuses, worktreesByRoot = {}) {
  if (!Array.isArray(statuses) || !statuses.length) return [];
  const statusByRoot = new Map(statuses.map((s) => [s.root, s]));
  const mainOf = new Map();
  const linkedOf = new Map();

  for (const list of Object.values(worktreesByRoot ?? {})) {
    if (!Array.isArray(list) || !list.length) continue;
    const main = list.find((w) => w.main) ?? list[0];
    if (!main?.path) continue;
    let bucket = linkedOf.get(main.path);
    if (!bucket) {
      bucket = new Map();
      linkedOf.set(main.path, bucket);
    }
    for (const wt of list) {
      if (!wt?.path || wt.bare || wt.main) continue;
      mainOf.set(wt.path, main.path);
      if (!bucket.has(wt.path)) bucket.set(wt.path, wt);
    }
  }

  const groups = [];
  for (const s of statuses) {
    const parent = mainOf.get(s.root);
    if (s.worktree && parent && statusByRoot.has(parent)) continue;
    const children = [];
    if (!s.worktree) {
      const bucket = linkedOf.get(s.root);
      if (bucket) {
        for (const wt of bucket.values()) {
          const added = statusByRoot.get(wt.path);
          children.push(added ? { kind: "added", status: added, wt } : { kind: "available", wt });
        }
      }
    } else {
      const list = worktreesByRoot?.[s.root];
      if (Array.isArray(list)) {
        for (const wt of list) {
          if (!wt?.path || wt.bare || wt.path === s.root || statusByRoot.has(wt.path)) continue;
          children.push({ kind: "available", wt });
        }
      }
    }
    groups.push({ status: s, children });
  }
  return groups;
}

const trimSlash = (p) => (typeof p === "string" && p.length > 1 ? p.replace(/\/+$/, "") : (p ?? ""));

/** Short display label for a repo root relative to the space folder. */
export function repoLabel(root, spaceCwd = "") {
  const r = trimSlash(root);
  const cwd = trimSlash(spaceCwd);
  if (!r) return "";
  if (cwd && r.startsWith(`${cwd}/`)) return r.slice(cwd.length + 1);
  const i = r.lastIndexOf("/");
  return i >= 0 ? r.slice(i + 1) : r;
}

/** Selects the active repository status: preferred root if present, otherwise the first one. */
export function pickActiveRepo(statuses, preferredRoot = null) {
  if (!Array.isArray(statuses) || !statuses.length) return null;
  if (preferredRoot) {
    const clean = trimSlash(preferredRoot);
    const hit = statuses.find((s) => trimSlash(s.root) === clean);
    if (hit) return hit;
  }
  return statuses[0];
}

/** Returns the most specific (deepest) repository status that owns `filePath`, or null. */
export function statusForFile(statuses, filePath) {
  if (!Array.isArray(statuses) || !statuses.length || !filePath) return null;
  let best = null;
  let bestLen = -1;
  for (const s of statuses) {
    const root = trimSlash(s?.root);
    if (!root) continue;
    const prefix = root === "/" ? "/" : `${root}/`;
    if (filePath.startsWith(prefix) && root.length > bestLen) {
      best = s;
      bestLen = root.length;
    }
  }
  return best;
}

/** The deepest repository that contains folder `dir` (the folder itself may be the root), or null. */
export const repoForDir = (statuses, dir) => (dir ? statusForFile(statuses, `${trimSlash(dir)}/`) : null);

/**
 * The repository Changes shows. Following the terminal, it is the one of the last focused terminal's folder; when
 * that folder is outside every repository (or no terminal was focused yet) it falls back to the Space's choice,
 * and `outside` says so for the header.
 */
export function shownRepo(statuses, { follow = "space", terminalDir = null, preferredRoot = null } = {}) {
  const fallback = pickActiveRepo(statuses, preferredRoot);
  if (follow !== "terminal") return { status: fallback, following: false, outside: false };
  const hit = repoForDir(statuses, terminalDir);
  return { status: hit ?? fallback, following: !!hit, outside: !!terminalDir && !hit };
}

export function splitPath(path) {
  const i = path.lastIndexOf("/");
  return i < 0 ? { name: path, dir: "" } : { name: path.slice(i + 1), dir: path.slice(0, i) };
}

/** Index of the hunk containing a 1-based line on the modified side, or the nearest one after it. */
export function hunkAt(hunks, line) {
  if (!hunks.length) return -1;
  const i = hunks.findIndex((h) => line < h.new_start + Math.max(1, h.new_lines));
  return i < 0 ? hunks.length - 1 : i;
}

/** Short Spanish relative time for a unix timestamp in seconds. */
export function relativeTime(unix, now = Date.now() / 1000) {
  const s = Math.max(0, now - unix);
  if (s < 60) return t("ahora");
  const units = [[31536000, t("a")], [2592000, t("mes")], [604800, t("sem")], [86400, t("d")], [3600, t("h")], [60, t("min")]];
  for (const [size, label] of units) if (s >= size) return `${Math.floor(s / size)} ${label}`;
  return t("ahora");
}

/** `HEAD -> main, origin/main, tag: v1` into display chips. */
export function refChips(refs) {
  return refs.flatMap((r) => {
    if (r.startsWith("HEAD -> ")) return [{ label: r.slice(8), kind: "head" }];
    if (r === "HEAD") return [{ label: "HEAD", kind: "head" }];
    if (r.startsWith("tag: ")) return [{ label: r.slice(5), kind: "tag" }];
    return [{ label: r, kind: r.includes("/") ? "remote" : "branch" }];
  });
}

// Higher wins when a folder holds several kinds of change.
const RANK = { "!": 5, M: 4, T: 4, R: 3, C: 3, A: 2, U: 2, D: 1 };

/**
 * Explorer colors from git status: absolute path → CSS color, for changed files and every
 * folder above them (a folder takes the most significant change inside it).
 * Accepts either a single Status or an array of Status objects.
 */
export function fileDecorations(statusOrStatuses) {
  const out = new Map();
  const list = Array.isArray(statusOrStatuses) ? statusOrStatuses : statusOrStatuses ? [statusOrStatuses] : [];
  if (!list.length) return out;
  const rank = new Map();
  const mark = (path, letter) => {
    if ((rank.get(path) ?? 0) >= RANK[letter]) return;
    rank.set(path, RANK[letter]);
    out.set(path, COLORS[letter]);
  };
  for (const status of list) {
    if (!status?.root) continue;
    const root = trimSlash(status.root);
    for (const e of status.entries) {
      const letter = e.conflict ? "!" : e.untracked ? "U" : e.y !== "." ? e.y : e.x;
      if (!RANK[letter]) continue;
      const rel = e.path.replace(/\/$/, "");
      mark(`${root}/${rel}`, letter);
      const parts = rel.split("/");
      for (let i = parts.length - 1; i > 0; i--) mark(`${root}/${parts.slice(0, i).join("/")}`, letter === "D" ? "M" : letter);
      mark(root, letter === "D" ? "M" : letter);
    }
  }
  return out;
}

const FULL_SHA = /^[0-9a-f]{40}$/i;

/** Sentinel ref for the current working tree (must match `capy_core::git::LOCAL_REF`). */
export const LOCAL_REF = ":local:";

export function isLocalRef(ref) {
  return ref === LOCAL_REF;
}

/** Abbreviates 40-char commit hashes to 7 chars while leaving branch/tag names intact. */
export function shortRef(ref) {
  if (!ref) return "";
  if (ref === LOCAL_REF) return t("local");
  return FULL_SHA.test(ref) ? ref.slice(0, 7) : ref;
}

/** True when both sides are full commit hashes, so the comparison can never change. */
export function isPinnedCompare(base, head) {
  return FULL_SHA.test(base ?? "") && FULL_SHA.test(head ?? "");
}

/** Orders two picked commits as `[base, head]`: the older one is the base, whatever the click order. */
export function orderCompareCommits(a, b) {
  return (a.time ?? 0) <= (b.time ?? 0) ? [a, b] : [b, a];
}

/** Compact label for a comparison pair (`main … feat` for merge-base, `a ↔ b` for direct). */
export function compareLabel(base, head, threeDot = true) {
  const mergeBase = threeDot && !isLocalRef(base);
  return `${shortRef(base)} ${mergeBase ? "…" : "↔"} ${shortRef(head)}`;
}

/** Sums additions and deletions across a `CompareFile[]` list. */
export function compareTotals(files) {
  let additions = 0;
  let deletions = 0;
  for (const f of files ?? []) {
    additions += f.additions ?? 0;
    deletions += f.deletions ?? 0;
  }
  return { additions, deletions };
}

/** Picks a sensible default base ref for CompareView given available refs and the active branch. */
export function defaultCompareBase(refs, currentBranch = null) {
  if (!Array.isArray(refs) || !refs.length) return "HEAD~1";
  const preferred = ["main", "master", "origin/main", "origin/master", "develop"];
  for (const cand of preferred) {
    if (cand !== currentBranch && refs.includes(cand)) return cand;
  }
  const other = refs.find((r) => r !== currentBranch);
  return other ?? refs[0];
}

/** True when an existing diff panel already displays the exact same diff target. */
export function sameDiffPanel(panel, state) {
  if (panel?.kind !== "diff") return false;
  const s = panel.state ?? {};
  return (
    (s.root ?? null) === (state.root ?? null) &&
    !!s.multi === !!state.multi &&
    (s.path ?? null) === (state.path ?? null) &&
    !!s.staged === !!state.staged &&
    !!s.compare === !!state.compare &&
    (s.commit ?? null) === (state.commit ?? null) &&
    (s.baseRef ?? null) === (state.baseRef ?? null) &&
    (s.headRef ?? null) === (state.headRef ?? null) &&
    !!s.threeDot === !!state.threeDot &&
    (s.prNumber ?? null) === (state.prNumber ?? null)
  );
}

/**
 * Makes a PR's base and head commits local (`git fetch` only when missing) so its files and diffs
 * come from the same `git_compare_*` calls as a ref comparison, three-dot like GitHub.
 */
export async function ensurePrCommits(invoke, { root, number, url, baseOid, headOid, host }) {
  if (!baseOid || !headOid) throw new Error(`PR #${number}: base/head`);
  await invoke("gh_pr_fetch", { root, number, url: url ?? "", baseOid, headOid, host });
}

/**
 * Marks for a diff's overview ruler, as percentages of the file height. `chunks` are line ranges
 * (`fromA`/`linesA` in the original, `fromB`/`linesB` in the modified, 1-based). Lane `a` shows
 * removed lines in red, lane `b` added lines in green. Side by side, each lane uses its own file's
 * scale; inline, both use the modified file (removed lines sit where they were removed).
 */
export function overviewMarks(chunks, { totalA, totalB, inline = false }) {
  const pct = (line, total) => (Math.max(0, line - 1) / Math.max(1, total)) * 100;
  const size = (lines, total) => (lines / Math.max(1, total)) * 100;
  const marks = [];
  for (const c of chunks) {
    if (c.linesA > 0) {
      marks.push(
        inline
          ? { lane: "a", top: pct(c.fromB, totalB), height: 0 }
          : { lane: "a", top: pct(c.fromA, totalA), height: size(c.linesA, totalA) },
      );
    }
    if (c.linesB > 0) marks.push({ lane: "b", top: pct(c.fromB, totalB), height: size(c.linesB, totalB) });
  }
  return marks;
}

/** Line of a file (1-based) under a click at `fraction` (0..1) of the overview ruler's height. */
export function overviewLine(fraction, total) {
  return Math.min(Math.max(1, total), Math.max(1, Math.floor(Math.min(1, Math.max(0, fraction)) * total) + 1));
}

/** Share of the width the original side takes when dragging the split at `x` within `width`. */
export function splitRatio(x, width, min = 0.15) {
  if (!(width > 0)) return 0.5;
  return Math.min(1 - min, Math.max(min, x / width));
}

/** Width of a resizable side tree dragged to `x` inside a panel `total` px wide. */
export function treeWidth(x, total, min = 140) {
  const max = Math.max(min, total * 0.7);
  return Math.round(Math.min(max, Math.max(min, x)));
}

/**
 * Overview of a ref comparison for the Compare tab: files per status (A/M/D/R, copies count as
 * added), authors by commits (from the summary's `log`), and the folders with most changed lines.
 */
export function compareOverview(summary, topDirs = 5) {
  const byStatus = { A: 0, M: 0, D: 0, R: 0 };
  const dirs = new Map();
  for (const f of summary?.files ?? []) {
    const key = f.status === "C" ? "A" : f.status in byStatus ? f.status : "M";
    byStatus[key]++;
    const slash = f.path.lastIndexOf("/");
    const dir = slash < 0 ? "" : f.path.slice(0, slash);
    const cur = dirs.get(dir) ?? { dir, files: 0, lines: 0 };
    cur.files++;
    cur.lines += (f.additions ?? 0) + (f.deletions ?? 0);
    dirs.set(dir, cur);
  }
  const authors = new Map();
  for (const c of summary?.log ?? []) {
    const cur = authors.get(c.author) ?? { name: c.author, commits: 0, last: 0 };
    cur.commits++;
    cur.last = Math.max(cur.last, c.time);
    authors.set(c.author, cur);
  }
  return {
    byStatus,
    authors: [...authors.values()].sort((a, b) => b.commits - a.commits || b.last - a.last || a.name.localeCompare(b.name)),
    dirs: [...dirs.values()].sort((a, b) => b.lines - a.lines || b.files - a.files || a.dir.localeCompare(b.dir)).slice(0, topDirs),
  };
}

/** Compare-tab state that shows a pull request: its exact commits, merge-base mode and PR context. */
export function prCompareModel(pr) {
  return {
    base: pr.baseRefOid || pr.baseRefName,
    head: pr.headRefOid || pr.headRefName,
    threeDot: true,
    pr: {
      number: pr.number,
      title: pr.title ?? "",
      url: pr.url ?? "",
      baseRefName: pr.baseRefName ?? "",
      headRefName: pr.headRefName ?? "",
      baseRefOid: pr.baseRefOid ?? "",
      headRefOid: pr.headRefOid ?? "",
    },
  };
}

const CHECK_ORDER = { failure: 0, pending: 1, success: 2, neutral: 3, skipped: 4 };

/** Counts of a PR's checks by state and the list sorted failures first, then running, then done. */
export function checkSummary(checks) {
  const counts = { failure: 0, pending: 0, success: 0, neutral: 0, skipped: 0 };
  for (const c of checks ?? []) counts[c.state in counts ? c.state : "neutral"]++;
  const sorted = [...(checks ?? [])].sort((a, b) => (CHECK_ORDER[a.state] ?? 3) - (CHECK_ORDER[b.state] ?? 3) || a.name.localeCompare(b.name));
  return { counts, sorted, running: counts.pending > 0 };
}

/**
 * Absolute date and time for git timestamps (unix seconds): "4 dic 12:02", with the year only
 * when it is not the current one. `opts.timeZone` exists for tests.
 */
export function dateTime(unix, { locale = getLang(), now = Date.now() / 1000, timeZone } = {}) {
  if (!Number.isFinite(unix)) return "";
  const date = new Date(unix * 1000);
  const year = (d) => new Intl.DateTimeFormat("en", { year: "numeric", timeZone }).format(d);
  const sameYear = year(date) === year(new Date(now * 1000));
  return new Intl.DateTimeFormat(locale, {
    day: "numeric",
    month: "short",
    ...(sameYear ? {} : { year: "numeric" }),
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
    timeZone,
  }).format(date);
}

/** "4 dic 12:02 · 2 h": absolute time plus how long ago, for unix seconds. */
export function dateTimeAgo(unix, now = Date.now() / 1000) {
  if (!Number.isFinite(unix)) return "";
  return `${dateTime(unix, { now })} · ${relativeTime(unix, now)}`;
}

/** Single-file diff panel state for one file of a multi-file comparison or PR diff. */
export function fileDiffState(multi, file) {
  const state = {
    root: multi.root ?? "",
    path: file.path,
    orig: file.orig ?? null,
    baseRef: multi.baseRef ?? null,
    headRef: multi.headRef ?? null,
    threeDot: multi.prNumber != null ? true : (multi.threeDot ?? true),
  };
  if (multi.prNumber != null) Object.assign(state, { prNumber: multi.prNumber, prUrl: multi.prUrl ?? "" });
  return state;
}

/** Fresh per-space Git panel state so switching spaces never leaks tabs, messages, or Compare refs. */
export function createGitModel() {
  return {
    tab: "changes",
    message: "",
    collapsed: {},
    compare: { root: "", base: "", head: "", threeDot: true, pr: null },
    history: { query: "", branch: "", expanded: null },
    prs: { state: "open", query: "" },
  };
}

/**
 * Syncs `compare.root` with the active repository root; when switching to a different repo,
 * clears branch/commit/PR refs so refs from the previous repo cannot fail in the new one.
 */
export function syncCompareRoot(compare, root) {
  const nextRoot = trimSlash(root);
  if (!compare || !nextRoot) return false;
  const prevRoot = trimSlash(compare.root);
  if (!prevRoot || prevRoot === nextRoot) {
    compare.root = nextRoot;
    return false;
  }
  compare.root = nextRoot;
  compare.base = "";
  compare.head = "";
  compare.threeDot = true;
  compare.pr = null;
  return true;
}
