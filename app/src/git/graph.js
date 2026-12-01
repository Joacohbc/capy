// Lays out commits (newest first, each with parent hashes) into lanes for a per-row SVG graph.
// Each row has its node column plus the segments crossing its top half ([fromLane, toLane], lane ->
// node or straight down) and its bottom half (node -> parent lanes, or straight down).

export const MAX_LANES = 16;

const freeSlot = (lanes) => {
  const i = lanes.indexOf(null);
  return i < 0 ? lanes.length : i;
};

const visible = ([a, b]) => a < MAX_LANES && b < MAX_LANES;

export function layoutGraph(commits) {
  let lanes = [];
  const rows = [];
  for (const commit of commits) {
    let col = lanes.indexOf(commit.hash);
    const expected = col >= 0;
    if (!expected) {
      col = freeSlot(lanes);
      lanes[col] = null;
    }
    const top = [];
    lanes.forEach((hash, i) => {
      if (hash === null) return;
      top.push(hash === commit.hash ? [i, col] : [i, i]);
    });
    const next = lanes.map((hash) => (hash === commit.hash ? null : hash));
    const [first, ...rest] = commit.parents;
    next[col] = first ?? null;
    const bottom = [];
    next.forEach((hash, i) => { if (hash !== null) bottom.push([i, i]); });
    for (const parent of rest) {
      let at = next.indexOf(parent);
      if (at < 0) {
        at = freeSlot(next);
        next[at] = parent;
      }
      bottom.push([col, at]);
    }
    while (next.length && next[next.length - 1] === null) next.pop();
    const width = Math.min(MAX_LANES, Math.max(lanes.length, next.length, col + 1));
    rows.push({ hash: commit.hash, col, top: top.filter(visible), bottom: bottom.filter(visible), width });
    lanes = next;
  }
  return rows;
}
