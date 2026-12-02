// The tile world pets walk on (.docs/domain-model.md §6): one grid fixed to the panel area,
// shared by every space, persisted as `$XDG_STATE_HOME/capy/pets-world.json`. Pure: every
// function returns a new world. Tiles are one-way platforms: only their top face is a floor.

export const GRID = 16;
export const MAX_TILES = 4000;
const MAX_CELL = 2000;

export const emptyWorld = () => ({ tiles: new Map() });
const key = (c, r) => `${c},${r}`;
const validCell = (c, r) => Number.isInteger(c) && Number.isInteger(r) && c >= 0 && r >= 0 && c < MAX_CELL && r < MAX_CELL;

export const cellAt = (x, y) => ({ c: Math.floor(x / GRID), r: Math.floor(y / GRID) });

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

/** The kind to draw at a cell: its `under` look when a solid tile sits on top of it (grass → dirt). */
export function tileLook(world, c, r, tiles) {
  const kind = world.tiles.get(key(c, r));
  const tile = tiles.get(kind);
  const above = tiles.get(world.tiles.get(key(c, r - 1)));
  return tile?.under && above?.solid ? tile.under : kind;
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

export const serializeWorld = (world) => JSON.stringify({ version: 1, tiles: each(world).map(({ c, r, kind }) => [c, r, kind]) });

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
  return { tiles };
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
