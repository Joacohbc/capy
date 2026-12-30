// Files that agents point out in the explorer, and the progress they report. Pure and in memory:
// both belong to the terminal (or folder) that sent them and go away with it.

export const MAX_MARKS = 200;
export const MARK_COLORS = Object.freeze({ info: "var(--accent)", success: "var(--success)", warning: "var(--warning)", danger: "var(--danger)" });

/** Marks `paths` for `owner` → the new list, or null when they do not fit. A path has one mark, the last. */
export function addMarks(marks, paths, { color = "info", note = "", owner, spaceId }) {
  const wanted = new Set(paths);
  const next = [...marks.filter((m) => !wanted.has(m.path)), ...[...wanted].map((path) => ({ path, color, note, owner, spaceId }))];
  return next.length > MAX_MARKS ? null : next;
}

/** Without the marks of `paths`, or without all the marks of `owner` when no path is given. */
export function removeMarks(marks, paths, owner = null) {
  const gone = new Set(paths ?? []);
  return marks.filter((m) => (gone.size ? !gone.has(m.path) : m.owner !== owner));
}

/** `0` to `100` or `done` → a number, `null` when done, or undefined when it is neither. */
export function parseProgress(value) {
  if (value === "done") return null;
  return /^\d{1,3}%?$/.test(value) && Number.parseInt(value, 10) <= 100 ? Number.parseInt(value, 10) : undefined;
}

/** What is left once only the terminals in `live` remain. Returns the same objects when nothing changes. */
export function pruneOwners({ marks, progress, docks = {}, reports = {} }, live) {
  const gone = (owner) => typeof owner === "number" && !live.has(owner);
  const keep = (byTerminal) => {
    const lost = Object.keys(byTerminal).some((id) => gone(Number(id)));
    return lost ? Object.fromEntries(Object.entries(byTerminal).filter(([id]) => !gone(Number(id)))) : byTerminal;
  };
  return {
    marks: marks.some((m) => gone(m.owner)) ? marks.filter((m) => !gone(m.owner)) : marks,
    progress: keep(progress),
    docks: keep(docks),
    reports: keep(reports),
  };
}
