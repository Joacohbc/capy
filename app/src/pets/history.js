// Undo/redo for build mode (.docs/domain-model.md §6). Worlds are immutable, so the history keeps
// whole snapshots: one per stroke, zone move or "delete all", taken before the change.

export const MAX_UNDO = 100;

export const emptyHistory = () => ({ past: [], future: [] });

/** Remembers `world` as the state to go back to; a new edit drops the redo branch. */
export const record = (history, world) => ({ past: [...history.past, world].slice(-MAX_UNDO), future: [] });

/** `{ history, world }` after going back one step from `current`, or null when there is nothing to undo. */
export function undo(history, current) {
  if (!history.past.length) return null;
  return { history: { past: history.past.slice(0, -1), future: [current, ...history.future] }, world: history.past[history.past.length - 1] };
}

/** `{ history, world }` after redoing one step from `current`, or null when there is nothing to redo. */
export function redo(history, current) {
  if (!history.future.length) return null;
  return { history: { past: [...history.past, current], future: history.future.slice(1) }, world: history.future[0] };
}
