// Pure layout tree operations. A tree node is either
//   { type: "split", id, dir: "row" | "column", ratio, a, b }   (row = side by side)
//   { type: "panel", id, kind, state }
// Every function returns a new tree and never mutates its input.

export const MIN_RATIO = 0.1;
export const MAX_RATIO = 0.9;

let counter = 0;
export function newId(prefix) {
  counter += 1;
  return `${prefix}-${Date.now().toString(36)}-${counter.toString(36)}`;
}

export function panel(kind, state = {}) {
  return { type: "panel", id: newId("p"), kind, state };
}

export function panels(node) {
  if (!node) return [];
  return node.type === "panel" ? [node] : [...panels(node.a), ...panels(node.b)];
}

export function findPanel(node, id) {
  return panels(node).find((p) => p.id === id) ?? null;
}

export function updatePanel(node, id, update) {
  if (node.type === "panel") return node.id === id ? { ...node, ...update(node) } : node;
  return { ...node, a: updatePanel(node.a, id, update), b: updatePanel(node.b, id, update) };
}

/** Splits along the longest side of the target rect (auto-tiling) unless `dir` is given. */
export function autoDir(rect) {
  return rect.w >= rect.h ? "row" : "column";
}

export function split(node, targetId, newPanel, dir) {
  if (node.type === "panel") {
    if (node.id !== targetId) return node;
    return { type: "split", id: newId("s"), dir, ratio: 0.5, a: node, b: newPanel };
  }
  return { ...node, a: split(node.a, targetId, newPanel, dir), b: split(node.b, targetId, newPanel, dir) };
}

/** Splits `targetId` and puts `moving` on its `side` (left, right, top or bottom). */
export function insertBeside(node, targetId, moving, side) {
  if (node.type === "panel") {
    if (node.id !== targetId) return node;
    const first = side === "left" || side === "top";
    const dir = side === "left" || side === "right" ? "row" : "column";
    return { type: "split", id: newId("s"), dir, ratio: 0.5, a: first ? moving : node, b: first ? node : moving };
  }
  return { ...node, a: insertBeside(node.a, targetId, moving, side), b: insertBeside(node.b, targetId, moving, side) };
}

/** Moves a panel to a whole `side` of the tree, with `share` (0 to 1) of it. A lone panel stays as it is. */
export function dockPanel(node, id, side, share) {
  const moving = findPanel(node, id);
  const rest = moving && remove(node, id);
  if (!rest) return node;
  const first = side === "left" || side === "top";
  const dir = side === "left" || side === "right" ? "row" : "column";
  return { type: "split", id: newId("s"), dir, ratio: first ? share : 1 - share, a: first ? moving : rest, b: first ? rest : moving };
}

/** Removes a panel; its sibling takes the parent's place. Returns null when the tree becomes empty. */
export function remove(node, id) {
  if (node.type === "panel") return node.id === id ? null : node;
  const a = remove(node.a, id);
  const b = remove(node.b, id);
  if (!a) return b;
  if (!b) return a;
  return a === node.a && b === node.b ? node : { ...node, a, b };
}

export function replacePanel(node, id, replacement) {
  if (node.type === "panel") return node.id === id ? replacement : node;
  return { ...node, a: replacePanel(node.a, id, replacement), b: replacePanel(node.b, id, replacement) };
}

export function swap(node, idA, idB) {
  const pa = findPanel(node, idA);
  const pb = findPanel(node, idB);
  if (!pa || !pb || idA === idB) return node;
  const walk = (n) => {
    if (n.type === "panel") return n.id === idA ? pb : n.id === idB ? pa : n;
    return { ...n, a: walk(n.a), b: walk(n.b) };
  };
  return walk(node);
}

/** Computes each panel's rect inside `box` ({x, y, w, h}). */
export function rects(node, box = { x: 0, y: 0, w: 1, h: 1 }, out = new Map()) {
  if (node.type === "panel") {
    out.set(node.id, box);
    return out;
  }
  if (node.dir === "row") {
    const w = box.w * node.ratio;
    rects(node.a, { x: box.x, y: box.y, w, h: box.h }, out);
    rects(node.b, { x: box.x + w, y: box.y, w: box.w - w, h: box.h }, out);
  } else {
    const h = box.h * node.ratio;
    rects(node.a, { x: box.x, y: box.y, w: box.w, h }, out);
    rects(node.b, { x: box.x, y: box.y + h, w: box.w, h: box.h - h }, out);
  }
  return out;
}

const EPSILON = 1e-6;

/** Closest panel in a direction ("left" | "right" | "up" | "down"), preferring the most overlap. */
export function neighbor(node, id, direction) {
  const all = rects(node);
  const from = all.get(id);
  if (!from) return null;
  const horizontal = direction === "left" || direction === "right";
  let best = null;
  for (const [otherId, r] of all) {
    if (otherId === id) continue;
    const touching = {
      left: Math.abs(r.x + r.w - from.x) < EPSILON,
      right: Math.abs(from.x + from.w - r.x) < EPSILON,
      up: Math.abs(r.y + r.h - from.y) < EPSILON,
      down: Math.abs(from.y + from.h - r.y) < EPSILON,
    }[direction];
    if (!touching) continue;
    const overlap = horizontal
      ? Math.min(from.y + from.h, r.y + r.h) - Math.max(from.y, r.y)
      : Math.min(from.x + from.w, r.x + r.w) - Math.max(from.x, r.x);
    if (overlap <= EPSILON) continue;
    if (!best || overlap > best.overlap) best = { id: otherId, overlap };
  }
  return best?.id ?? null;
}

/**
 * Moves the border of the nearest ancestor split matching the arrow's axis in the arrow's
 * direction (i3-style): the panel grows when it sits before that border's far side, shrinks otherwise.
 */
export function resize(node, id, direction, delta) {
  const horizontal = direction === "left" || direction === "right";
  const sign = direction === "right" || direction === "down" ? 1 : -1;
  const walk = (n) => {
    if (n.type === "panel") return { node: n, found: n.id === id, done: false };
    const left = walk(n.a);
    const right = left.found ? { node: n.b, found: false, done: false } : walk(n.b);
    if (!left.found && !right.found) return { node: n, found: false, done: false };
    const next = { ...n, a: left.node, b: right.node };
    const done = left.done || right.done;
    if (!done && (n.dir === "row") === horizontal) {
      next.ratio = Math.min(MAX_RATIO, Math.max(MIN_RATIO, n.ratio + sign * delta));
      return { node: next, found: true, done: true };
    }
    return { node: next, found: true, done };
  };
  return walk(node).node;
}

export function setRatio(node, splitId, ratio) {
  if (node.type === "panel") return node;
  const clamped = Math.min(MAX_RATIO, Math.max(MIN_RATIO, ratio));
  if (node.id === splitId) return { ...node, ratio: clamped };
  return { ...node, a: setRatio(node.a, splitId, ratio), b: setRatio(node.b, splitId, ratio) };
}

/** Drops unknown shapes from persisted JSON so a corrupt session never breaks rendering. */
export function sanitize(node) {
  if (!node || typeof node !== "object") return null;
  if (node.type === "panel" && typeof node.id === "string" && typeof node.kind === "string") {
    return { type: "panel", id: node.id, kind: node.kind, state: node.state ?? {} };
  }
  if (node.type === "split" && (node.dir === "row" || node.dir === "column")) {
    const a = sanitize(node.a);
    const b = sanitize(node.b);
    if (!a) return b;
    if (!b) return a;
    const ratio = Number.isFinite(node.ratio) ? Math.min(MAX_RATIO, Math.max(MIN_RATIO, node.ratio)) : 0.5;
    return { type: "split", id: node.id ?? newId("s"), dir: node.dir, ratio, a, b };
  }
  return null;
}

/** Default box for a panel that starts floating: centred, a bit over half the area. */
export const FLOAT_BOX = Object.freeze({ x: 0.2, y: 0.15, w: 0.6, h: 0.65 });

/** Keeps a floating box inside the layout area and above a minimum size (fractions 0..1). */
export function clampBox(box, min = 0.12) {
  const w = Math.min(1, Math.max(min, box.w));
  const h = Math.min(1, Math.max(min, box.h));
  return { x: Math.min(1 - w, Math.max(0, box.x)), y: Math.min(1 - h, Math.max(0, box.y)), w, h };
}

/** The tree without floating panels: what the tiled layout lays out. */
export function docked(node, floats = {}) {
  let out = node;
  for (const id of Object.keys(floats)) out = out && remove(out, id);
  return out;
}
