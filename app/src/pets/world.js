// The tile world pets walk on (.docs/domain-model.md §6): one grid over the whole window, shared
// by every space, persisted as `$XDG_STATE_HOME/capy/pets-world.json` with the window size it was
// laid out for (`ref`); `project` moves each island when the window changes. Pure: every function
// returns a new world. Tiles are one-way platforms: only their top face is a floor.

export const GRID = 16;
export const MAX_TILES = 4000;
const MAX_CELL = 2000;

export const emptyWorld = () => ({ tiles: new Map() });
const key = (c, r) => `${c},${r}`;
const validCell = (c, r) => Number.isInteger(c) && Number.isInteger(r) && c >= 0 && r >= 0 && c < MAX_CELL && r < MAX_CELL;

export const cellAt = (x, y) => ({ c: Math.floor(x / GRID), r: Math.floor(y / GRID) });

/**
 * The window as the world sees it at `scale` (pets.size): whole cells of GRID px, so a world laid out,
 * edited and stored at one size keeps its reference. Edits must store this as `ref`, not the real
 * window: storing the real size at 2× made every edit move the whole build.
 */
export const worldArea = (w, h, scale = 1) => ({ w: Math.floor(w / (GRID * scale)) * GRID, h: Math.floor(h / (GRID * scale)) * GRID });

/**
 * Floors and spots (px on the GRID) as drawn `scale` times bigger: the `pets.size` setting grows the
 * tiles with the pets, so the world stays in cells and only its pixels change.
 */
export function scaleSpots(list, scale) {
  if (scale === 1) return list;
  const k = (v) => (v === undefined ? v : v * scale);
  return list.map((s) => ({ ...s, x: k(s.x), y: k(s.y), x1: k(s.x1), x2: k(s.x2) }));
}

/** The tile kind at a cell, or undefined. */
export const tileAt = (world, { c, r }) => world.tiles.get(key(c, r));

export function paint(world, cells, kind) {
  const tiles = new Map(world.tiles);
  for (const { c, r } of cells) {
    if (!validCell(c, r) || (tiles.size >= MAX_TILES && !tiles.has(key(c, r)))) continue;
    tiles.set(key(c, r), kind);
  }
  return { tiles };
}

export function erase(world, cells) {
  const tiles = new Map(world.tiles);
  for (const { c, r } of cells) tiles.delete(key(c, r));
  return { tiles };
}

/** Cells on the line between two pointer samples (Bresenham), so fast strokes leave no gaps. */
export function lineCells(a, b) {
  const cells = [];
  let { c, r } = a;
  const dc = Math.abs(b.c - c);
  const dr = -Math.abs(b.r - r);
  const sc = c < b.c ? 1 : -1;
  const sr = r < b.r ? 1 : -1;
  let err = dc + dr;
  for (;;) {
    cells.push({ c, r });
    if (c === b.c && r === b.r) return cells;
    const e2 = 2 * err;
    if (e2 >= dr) { err += dr; c += sc; }
    if (e2 <= dc) { err += dc; r += sr; }
  }
}

const each = (world) => [...world.tiles].map(([k, kind]) => { const [c, r] = k.split(",").map(Number); return { c, r, kind }; });

/** One floor per horizontal run of solid tiles whose cell above is not solid. */
export function tileFloors(world, isSolid) {
  const solidAt = (c, r) => { const kind = world.tiles.get(key(c, r)); return kind !== undefined && isSolid(kind); };
  const tops = each(world).filter(({ c, r, kind }) => isSolid(kind) && !solidAt(c, r - 1)).sort((a, b) => a.r - b.r || a.c - b.c);
  const floors = [];
  for (const { c, r } of tops) {
    const last = floors[floors.length - 1];
    if (last && last.r === r && last.c2 === c) last.c2 = c + 1;
    else floors.push({ r, c1: c, c2: c + 1 });
  }
  return floors.map(({ r, c1, c2 }) => ({ y: r * GRID, x1: c1 * GRID, x2: c2 * GRID, tile: true }));
}

/** The water's surface: one floor per horizontal run of liquid tiles whose cell above is not liquid. */
export function liquidFloors(world, isLiquid) {
  return tileFloors(world, isLiquid).map((f) => ({ ...f, liquid: true }));
}

/** Resting tiles (cushions, baskets): the point a pet curls up on (the cell's bottom center). */
export const restSpots = (world, isRest) =>
  each(world).filter((t) => isRest(t.kind)).map(({ c, r }) => ({ c, r, x: (c + 0.5) * GRID, y: (r + 1) * GRID }));

/**
 * The kind to draw at a cell: its `under` look when a solid tile sits on top of it (grass → dirt),
 * or, for water, when more water sits on top of it (the surface → deep water).
 */
export function tileLook(world, c, r, tiles) {
  const kind = world.tiles.get(key(c, r));
  const tile = tiles.get(kind);
  const above = tiles.get(world.tiles.get(key(c, r - 1)));
  return tile?.under && (above?.solid || (tile.liquid && above?.liquid)) ? tile.under : kind;
}

export const cells = each;

/** The square of `size` cells a brush covers around a cell (paint-style pencil and eraser sizes). */
export function brushCells({ c, r }, size) {
  const o = Math.floor((size - 1) / 2);
  const out = [];
  for (let dr = 0; dr < size; dr++) for (let dc = 0; dc < size; dc++) if (c - o + dc >= 0 && r - o + dr >= 0) out.push({ c: c - o + dc, r: r - o + dr });
  return out;
}

/** A selection from two corner cells, inclusive. */
export const normRect = (a, b) => ({ c1: Math.min(a.c, b.c), r1: Math.min(a.r, b.r), c2: Math.max(a.c, b.c), r2: Math.max(a.r, b.r) });
export const inRect = (rect, { c, r }) => c >= rect.c1 && c <= rect.c2 && r >= rect.r1 && r <= rect.r2;
export const rectCells = (rect) => Array.from({ length: (rect.c2 - rect.c1 + 1) * (rect.r2 - rect.r1 + 1) }, (_, i) => ({ c: rect.c1 + (i % (rect.c2 - rect.c1 + 1)), r: rect.r1 + Math.floor(i / (rect.c2 - rect.c1 + 1)) }));

/** Moves the tiles inside `rect` by (dc, dr): they overwrite the destination; cells pushed off the grid are dropped. */
export function moveRegion(world, rect, dc, dr) {
  const tiles = new Map(world.tiles);
  const moving = each(world).filter((t) => inRect(rect, t));
  for (const t of moving) tiles.delete(key(t.c, t.r));
  for (const t of moving) if (validCell(t.c + dc, t.r + dr)) tiles.set(key(t.c + dc, t.r + dr), t.kind);
  return { tiles };
}

/**
 * Food tiles, the point a pet eats from (the cell's bottom center) and their category. `foodOf(kind)`
 * is undefined for a tile that is not food, else its category (null: any pet eats it).
 */
export const foodSpots = (world, foodOf) =>
  each(world)
    .filter((t) => foodOf(t.kind) !== undefined)
    .map(({ c, r, kind }) => ({ c, r, x: (c + 0.5) * GRID, y: (r + 1) * GRID, category: foodOf(kind) }));

/**
 * v2 keeps the window size (px) the tiles were laid out for (`ref`), so `project` can move them
 * when the window changes. v1 worlds (no `ref`) were relative to the panel area: see `migrateWorld`.
 */
export const serializeWorld = (world) =>
  JSON.stringify({ version: 2, ...(world.ref ? { ref: world.ref } : {}), tiles: each(world).map(({ c, r, kind }) => [c, r, kind]) });

const validRef = (ref) => ref && [ref.w, ref.h].every((n) => typeof n === "number" && Number.isFinite(n) && n > 0 && n < 100_000) ? { w: ref.w, h: ref.h } : null;

export function parseWorld(text) {
  let raw;
  try {
    raw = JSON.parse(text);
  } catch {
    return emptyWorld();
  }
  const tiles = new Map();
  for (const entry of Array.isArray(raw?.tiles) ? raw.tiles : []) {
    if (!Array.isArray(entry) || tiles.size >= MAX_TILES) continue;
    const [c, r, kind] = entry;
    if (validCell(c, r) && typeof kind === "string" && kind) tiles.set(key(c, r), kind);
  }
  return { tiles, ref: validRef(raw?.ref) };
}

/**
 * The stored world after a pet eats the tile drawn at `cell` on a window of `size`. It erases the
 * stored cell, so the layout keeps its reference size; but when that splits an island and a part
 * would then move, it stores what is drawn instead (at this size), so nothing under the pets jumps.
 */
export function eraseDrawn(world, size, cell) {
  const drawn = erase(project(world, size), [cell]);
  const at = baseCell(world, size, cell);
  if (!at) return world;
  const kept = { ...erase(world, [at]), ref: world.ref };
  const shown = project(kept, size);
  const same = shown.tiles.size === drawn.tiles.size && [...shown.tiles].every(([k, kind]) => drawn.tiles.get(k) === kind);
  return same ? kept : { tiles: drawn.tiles, ref: { w: size.w, h: size.h } };
}

/** A v1 world laid out on the panel area, moved onto the window grid (`offset`: the panel area's origin, px). */
export function migrateWorld(world, offset, size) {
  const dc = Math.floor(offset.x / GRID);
  const dr = Math.floor(offset.y / GRID);
  const tiles = new Map();
  for (const { c, r, kind } of each(world)) if (validCell(c + dc, r + dr)) tiles.set(key(c + dc, r + dr), kind);
  return { tiles, ref: { w: size.w, h: size.h } };
}

const islandCache = new WeakMap();

/** Groups of touching tiles (sides or corners), each with its bounding box in cells. Cached per world (worlds are immutable). */
export function islands(world) {
  if (!islandCache.has(world.tiles)) islandCache.set(world.tiles, findIslands(world));
  return islandCache.get(world.tiles);
}

function findIslands(world) {
  const seen = new Set();
  const out = [];
  for (const start of world.tiles.keys()) {
    if (seen.has(start)) continue;
    seen.add(start);
    const queue = [start];
    const list = [];
    while (queue.length) {
      const k = queue.pop();
      const [c, r] = k.split(",").map(Number);
      list.push({ c, r, kind: world.tiles.get(k) });
      for (let dr = -1; dr <= 1; dr++) for (let dc = -1; dc <= 1; dc++) {
        const n = key(c + dc, r + dr);
        if (!seen.has(n) && world.tiles.has(n)) { seen.add(n); queue.push(n); }
      }
    }
    const cs = list.map((t) => t.c);
    const rs = list.map((t) => t.r);
    out.push({ cells: list, c1: Math.min(...cs), r1: Math.min(...rs), c2: Math.max(...cs), r2: Math.max(...rs) });
  }
  return out;
}

/** Where an island starting at `start` (span `len`) goes: the same share of the free room, inside the window. */
function shareOf(start, len, refCells, cells) {
  const now = Math.max(0, cells - len);
  const room = refCells - len;
  const placed = room > 0 ? Math.round((start / room) * now) : start;
  return Math.min(Math.max(placed, 0), now);
}

/**
 * The world as drawn on a window of `size` px: each island moves whole and keeps its relative place
 * (an island at 70 % of the width stays at 70 %), never off the window. Without `ref`, or at the
 * reference size, the world is returned untouched; the stored world never changes, so going back
 * to a size restores the layout.
 */
export function project(world, size) {
  const moves = islandMoves(world, size);
  if (!moves) return world;
  const tiles = new Map();
  for (const { island, dc, dr } of moves) for (const { c, r, kind } of island.cells) tiles.set(key(c + dc, r + dr), kind);
  return { tiles, ref: world.ref };
}

/**
 * How far each island moves on a window of `size`, or null when nothing moves. Islands that would
 * touch or overlap once placed (they get closer as the window shrinks, since they keep their size)
 * are merged into one group that moves whole, until no two groups touch: builds never run into
 * each other and close ones keep their gap.
 */
function islandMoves(world, size) {
  const ref = world.ref;
  if (!ref || !size?.w || !size?.h) return null;
  const [refCols, refRows, cols, rows] = [ref.w, ref.h, size.w, size.h].map((n) => Math.floor(n / GRID));
  if (refCols === cols && refRows === rows) return null;
  let groups = islands(world).map((island) => ({ members: [island], c1: island.c1, r1: island.r1, c2: island.c2, r2: island.r2 }));
  const place = (g) => ({
    dc: shareOf(g.c1, g.c2 - g.c1 + 1, refCols, cols) - g.c1,
    dr: shareOf(g.r1, g.r2 - g.r1 + 1, refRows, rows) - g.r1,
  });
  for (;;) {
    const placed = groups.map((g) => ({ g, ...place(g) }));
    const merged = mergeTouching(placed);
    if (merged.length === groups.length) return placed.flatMap(({ g, dc, dr }) => g.members.map((island) => ({ island, dc, dr })));
    groups = merged;
  }
}

/** Bucket size (cells) of the spatial hash that finds touching groups without comparing every pair. */
const BUCKET = 16;

/** Joins placed groups whose boxes touch or overlap (with one cell around them) into one. */
function mergeTouching(placed) {
  const parent = placed.map((_, i) => i);
  const root = (i) => (parent[i] === i ? i : (parent[i] = root(parent[i])));
  const boxes = placed.map(({ g, dc, dr }) => ({ c1: g.c1 + dc - 1, r1: g.r1 + dr - 1, c2: g.c2 + dc + 1, r2: g.r2 + dr + 1 }));
  const buckets = new Map();
  boxes.forEach((a, i) => {
    for (let bc = Math.floor(a.c1 / BUCKET); bc <= Math.floor(a.c2 / BUCKET); bc++) {
      for (let br = Math.floor(a.r1 / BUCKET); br <= Math.floor(a.r2 / BUCKET); br++) {
        const k = key(bc, br);
        const list = buckets.get(k) ?? [];
        for (const j of list) {
          const b = boxes[j];
          if (a.c1 <= b.c2 - 1 && b.c1 <= a.c2 - 1 && a.r1 <= b.r2 - 1 && b.r1 <= a.r2 - 1) parent[root(i)] = root(j);
        }
        list.push(i);
        buckets.set(k, list);
      }
    }
  });
  const out = new Map();
  placed.forEach(({ g }, i) => {
    const k = root(i);
    const prev = out.get(k);
    out.set(k, prev
      ? { members: prev.members.concat(g.members), c1: Math.min(prev.c1, g.c1), r1: Math.min(prev.r1, g.r1), c2: Math.max(prev.c2, g.c2), r2: Math.max(prev.r2, g.r2) }
      : g);
  });
  return [...out.values()];
}

/** The stored cell drawn at `cell` on a window of `size` (the last island drawn there wins), or null. */
export function baseCell(world, size, cell) {
  const moves = islandMoves(world, size);
  if (!moves) return world.tiles.has(key(cell.c, cell.r)) ? cell : null;
  let found = null;
  for (const { island, dc, dr } of moves) {
    const from = { c: cell.c - dc, r: cell.r - dr };
    if (island.cells.some((t) => t.c === from.c && t.r === from.r)) found = from;
  }
  return found;
}

/** The tiles inside `rect` as a structure `{ w, h, tiles: [[col, row, kind]] }` trimmed to their bounding box, or null. */
export function extractStructure(world, rect) {
  const inside = each(world).filter((t) => inRect(rect, t));
  if (!inside.length) return null;
  const c0 = Math.min(...inside.map((t) => t.c));
  const r0 = Math.min(...inside.map((t) => t.r));
  return {
    w: Math.max(...inside.map((t) => t.c)) - c0 + 1,
    h: Math.max(...inside.map((t) => t.r)) - r0 + 1,
    tiles: inside.map((t) => [t.c - c0, t.r - r0, t.kind]),
  };
}

/** The top-left cell where a structure goes when its bottom-center is placed on `at` (the cursor). */
export const stampOrigin = (structure, at) => ({ c: at.c - Math.floor(structure.w / 2), r: at.r - structure.h + 1 });

/** Paints a structure with its bottom-center on `at`; it overwrites what is there and cells off the grid are dropped. */
export function stampStructure(world, structure, at) {
  const o = stampOrigin(structure, at);
  let next = world;
  const byKind = new Map();
  for (const [c, r, kind] of structure.tiles) byKind.set(kind, [...(byKind.get(kind) ?? []), { c: o.c + c, r: o.r + r }]);
  for (const [kind, list] of byKind) next = paint(next, list, kind);
  return next;
}

const MAX_STRUCTURES = 50;

/** The user's saved structures, `$XDG_STATE_HOME/capy/pets-structures.json`. */
export const serializeStructures = (list) => JSON.stringify({ version: 1, structures: list });

export function parseStructures(text) {
  let raw;
  try {
    raw = JSON.parse(text);
  } catch {
    return [];
  }
  const out = [];
  for (const s of Array.isArray(raw?.structures) ? raw.structures.slice(0, MAX_STRUCTURES) : []) {
    if (!s || typeof s.id !== "string" || typeof s.name !== "string" || !Array.isArray(s.tiles)) continue;
    const tiles = s.tiles.filter((t) => Array.isArray(t) && validCell(t[0], t[1]) && typeof t[2] === "string" && t[2]);
    if (!tiles.length) continue;
    out.push({ id: s.id, name: s.name.slice(0, 40), w: Math.max(...tiles.map((t) => t[0])) + 1, h: Math.max(...tiles.map((t) => t[1])) + 1, tiles });
  }
  return out;
}
