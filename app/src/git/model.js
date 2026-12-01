// Groups `git status` entries into VS Code's SCM sections.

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
