// Pet state machine (.docs/domain-model.md §6): idle ⇄ walk | sit → sleep, walk → eat (food),
// walk → curl (a resting tile), walk → peek (an edge with a drop) → walk back, drag → fall → land →
// idle; flyers: → fly → land; on water: swim (swimmers go in, the others swim back to the shore);
// petted: → pet → idle. A pet linked to an agent's terminal follows its `mood`: walks around while
// the agent works, hops in place while it waits for the user.
// Pure: every function returns a new pet. Coordinates are layer pixels; `y` is the feet line.
// `anims` is a spec's animations (state → variants, see spec.js); `v` is the playing variant.

export const GRAVITY = 1800;
export const HOP_SPEED = 420;
export const MAX_THROW = 1400;
export const FLOOR_INSET = 8;
/**
 * How far up (px) and sideways a pet can jump to reach a platform. These reaches, STEP and the food
 * reach are at pets.size 1: callers pass the size (`ctx.scale`) and they grow with the tiles, or a
 * one-cell stair turns into a wall from 1.5× up.
 */
export const JUMP_UP = 120;
export const JUMP_REACH = 96;
/** Chance to walk off a platform edge (onto a lower platform), or to jump up when a platform is in reach. */
const WALK_OFF = 0.3;
const JUMP_UP_CHANCE = 0.3;
/** Chance to go for food on its floor when choosing what to do next. */
const FOOD_CHANCE = 0.7;
/** Food counts as on a floor when its bottom is this close above it (px), or slightly below. */
const FOOD_ABOVE = 20;
const FOOD_BELOW = 8;
/** Snout offset from the pet's center while eating, as a fraction of its width. */
export const SNOUT = 0.42;
const EPS = 0.5;
const SPRING = 70;
const DAMPING = 7;
const MAX_TILT = 35;
const TILT_PER_SPEED = 0.05;

/** Seconds a looping variant stays in each state: [min, max]. */
const DURATION = { idle: [1.5, 4], walk: [2, 7], sit: [3, 8], sleep: [8, 20], land: [0.25, 0.25], eat: [2.5, 4], peek: [1.5, 3], swim: [3, 8], curl: [10, 30], pet: [2, 3] };
/** Chance to stop and look down when it reaches an edge with a drop ahead, instead of turning right away. */
const PEEK_CHANCE = 0.5;
const MOVING = new Set(["walk", "fall", "drag", "land", "fly", "climb", "swim"]);
/** Chance to go curl up on a resting tile of its floor when choosing what to do next. */
const REST_CHANCE = 0.35;
/** Being petted lasts at least this long (s); each new rub extends it. */
const PET_TIME = 2;
/** In water: how much of the pet is under the surface, its speed (× walking) and its bob (px, rad/s). */
const SWIM_SINK = 0.4;
const SWIM_SPEED = 0.7;
const SWIM_BOB = 1.5;
const SWIM_BOB_SPEED = 3;
/** Chance a swimmer climbs out at a shore, and to turn around when its swim time ends. */
const SWIM_EXIT = 0.4;
const SWIM_TURN = 0.5;
/** Chance a swimmer jumps out of the water (to a floor in reach) when its swim time ends. */
const SWIM_JUMP_OUT = 0.3;
/** A hop up or down a step lasts this long at least (s) and rises this much above its path (px). */
const CLIMB_TIME = 0.28;
const CLIMB_ARC = 7;
/** Flyers: chance to take off when choosing what to do next, flight speed (× walking speed), points in the air before landing. */
const FLY_CHANCE = 0.6;
const FLY_SPEED = 3;
/** A flight crosses 2–5 points spread over the whole layer before landing. */
const MIN_WAYPOINTS = 2;
const MAX_WAYPOINTS = 5;
/** Flyers bob up and down while flying (px, rad/s). */
const FLY_BOB = 3;
const FLY_BOB_SPEED = 5;

/**
 * Card bottoms and `extra` floors (tile platforms) from top to bottom, then the window floor, which
 * is always last. Card floors are inset by the card radius so a pet never stands on a rounded corner.
 */
export function floorsFrom(rects, bounds, extra = []) {
  const cards = rects
    .filter((r) => r.w > 2 * FLOOR_INSET && r.y + r.h > 0 && r.y + r.h <= bounds.h + EPS)
    .map((r) => ({ y: r.y + r.h, x1: r.x + FLOOR_INSET, x2: r.x + r.w - FLOOR_INSET }));
  const inside = extra.filter((f) => f.y > 0 && f.y < bounds.h - EPS && f.x1 < bounds.w).map((f) => ({ ...f, x2: Math.min(f.x2, bounds.w) }));
  return [...[...cards, ...inside].sort((a, b) => a.y - b.y || a.x1 - b.x1), { y: bounds.h, x1: 0, x2: bounds.w }];
}

/** How far in (px) a pet's center must be from a platform's end: its feet must be on a tile. */
const FOOT = 4;
/** A pet walks up or down a step of at most this height (one tile) instead of turning or falling. */
const STEP = 20;

const center = (pet) => pet.x + pet.w / 2;
/**
 * Where the pet's center may be on a floor. On a card its whole body stays on it; on a tile platform
 * only its feet need support, so a pet can stand on a step narrower than itself.
 */
const centerRange = (floor, w) => (floor.tile ? [floor.x1 + FOOT, floor.x2 - FOOT] : [floor.x1 + w / 2, floor.x2 - w / 2]);
/** Whether a floor holds a pet centered at `c`: a card when it is wide enough and under its center (then clamped onto it), a platform under its feet. */
const fitsAt = (floor, w, c) => (floor.tile ? floor.x1 + FOOT <= c && c <= floor.x2 - FOOT : floor.x2 - floor.x1 >= w && floor.x1 <= c && c <= floor.x2);
const within = (floor, w, c) => {
  const [lo, hi] = centerRange(floor, w);
  return lo <= c && c <= hi;
};
const fits = (floor, pet) => fitsAt(floor, pet.w, center(pet));
const ground = (floors) => floors[floors.length - 1];
const clampCenter = (c, floor, w) => {
  const [lo, hi] = centerRange(floor, w);
  return Math.min(Math.max(c, lo), Math.max(lo, hi));
};
const clampX = (x, floor, w) => clampCenter(x + w / 2, floor, w) - w / 2;

/** The highest floor at or below the pet that it fits on; the window floor when none does. */
export const floorBelow = (floors, pet) => floors.find((f) => f.y >= pet.y - EPS && fits(f, pet)) ?? ground(floors);

const floorOf = (floors, pet) => floors.find((f) => Math.abs(f.y - pet.y) < 1 && fits(f, pet));
export const onFloor = (pet, floors) => Boolean(floorOf(floors, pet));

/** Smooth frames are needed while a pet moves or still swings. */
export const isMoving = (pet) => MOVING.has(pet.state) || Math.abs(pet.angle ?? 0) > 0.5 || Math.abs(pet.av ?? 0) > 0.5;

function pickVariant(variants, rng) {
  if (!variants?.length) return 0;
  const total = variants.reduce((sum, v) => sum + v.weight, 0);
  let roll = rng() * total;
  for (let i = 0; i < variants.length; i++) {
    roll -= variants[i].weight;
    if (roll < 0) return i;
  }
  return variants.length - 1;
}

export function enter(pet, state, rng, anims = {}) {
  const v = pickVariant(anims[state], rng);
  const variant = anims[state]?.[v];
  const [min, max] = DURATION[state] ?? [0, 0];
  const left = variant && !variant.loop ? variant.frames / variant.fps : min + (max - min) * rng();
  return { ...pet, state, t: 0, v, left };
}

export const pick = (pet) => ({ ...pet, state: "drag", t: 0, v: 0, vx: 0, vy: 0, leaving: false, route: null, climb: null });

/**
 * Takes off on a route: MIN_WAYPOINTS–MAX_WAYPOINTS points over the whole layer, then a landing spot on a random
 * floor that holds the pet (a platform, a card or the window floor).
 */
function takeOff(pet, floors, rng, anims, swims = false) {
  const g = ground(floors);
  const route = [];
  const hops = MIN_WAYPOINTS + Math.floor(rng() * (MAX_WAYPOINTS - MIN_WAYPOINTS + 1));
  for (let i = 0; i < hops; i++) {
    route.push({ x: rng() * Math.max(0, g.x2 - pet.w), y: pet.h + rng() * Math.max(0, g.y * 0.85 - pet.h) });
  }
  const landable = floors.filter((f) => {
    if (f.liquid && !swims) return false;
    const [lo, hi] = centerRange(f, pet.w);
    return lo <= hi && (!f.tile || f.x2 - f.x1 >= 2 * FOOT + 1);
  });
  const f = landable[Math.floor(rng() * landable.length)] ?? g;
  const [lo, hi] = centerRange(f, pet.w);
  route.push({ x: lo + rng() * Math.max(0, hi - lo) - pet.w / 2, y: f.y, land: true });
  return { ...enter(pet, "fly", rng, anims), route, goal: null, leaving: false, vx: 0, vy: 0 };
}

/** Flies straight to the next point of its route; at the last one it lands, or falls if that floor is gone. */
function flying(pet, dt, speed, floors, rng, anims) {
  const [next, ...rest] = pet.route ?? [];
  if (!next) return { ...pet, state: "fall", t: 0, v: 0, vy: 0, route: null };
  const dx = next.x - pet.x;
  const dy = next.y - pet.y;
  const dist = Math.hypot(dx, dy);
  const reach = speed * dt;
  if (dist <= reach) {
    const at = { ...pet, x: next.x, y: next.y, t: pet.t + dt };
    if (rest.length) return { ...at, route: rest };
    return floorOf(floors, at) ? enter({ ...at, route: null }, "land", rng, anims) : { ...at, state: "fall", t: 0, v: 0, vy: 0, route: null };
  }
  const dir = dx > 1 ? 1 : dx < -1 ? -1 : pet.dir;
  return swing({ ...pet, x: pet.x + (dx / dist) * reach, y: pet.y + (dy / dist) * reach, dir, t: pet.t + dt }, 0, dt);
}

/** The nearest platform above the pet that it can jump onto, or null. */
export function jumpTarget(pet, floors, k = 1) {
  let best = null;
  for (const f of floors) {
    const up = pet.y - f.y;
    const [lo, hi] = centerRange(f, pet.w);
    if (up < 4 || up > JUMP_UP * k || lo > hi) continue;
    const landing = clampCenter(center(pet), f, pet.w);
    if (Math.abs(landing - center(pet)) > JUMP_REACH * k) continue;
    if (!best || up < pet.y - best.y) best = f;
  }
  return best;
}

const edible = (f, diet) => !diet || f.category == null || diet.includes(f.category);

/** The closest food in its diet on the pet's floor, or null. */
function foodOn(floor, food, pet, diet, k = 1) {
  let best = null;
  for (const f of food) {
    if (!edible(f, diet) || f.x < floor.x1 || f.x > floor.x2 || f.y < floor.y - FOOD_ABOVE * k || f.y > floor.y + FOOD_BELOW * k) continue;
    if (!best || Math.abs(f.x - center(pet)) < Math.abs(best.x - center(pet))) best = f;
  }
  return best;
}

const sameCell = (a, b) => a.c === b.c && a.r === b.r;

/** The closest resting tile on the pet's floor, or null. */
function restOn(floor, rest, pet, k = 1) {
  let best = null;
  for (const f of rest) {
    if (f.x < floor.x1 || f.x > floor.x2 || f.y < floor.y - FOOD_ABOVE * k || f.y > floor.y + FOOD_BELOW * k) continue;
    if (!best || Math.abs(f.x - center(pet)) < Math.abs(best.x - center(pet))) best = f;
  }
  return best;
}

/** While its agent works it walks more; while the agent waits it hops in place this often. */
const WORKING_WALK = 0.75;
const WAITING_HOP = 0.4;

/** Its agent started working or waits for the user: a resting pet gets up, and one on its way to a cushion lets it be. */
export function rouse(pet, rng, anims = {}) {
  if (["sleep", "curl", "sit"].includes(pet.state)) return { ...enter(pet, "idle", rng, anims), goal: null };
  if (pet.goal?.kind === "rest") return { ...pet, goal: null };
  return pet;
}

/**
 * How a pet reacts when its agent's state changes from `before` to `mood`: it gets up when the agent
 * starts working or waits, and hops (`cheer: true`, for a heart) when the agent finishes its turn.
 */
export function moodChange(pet, before, mood, rng, anims = {}) {
  if (mood === "working" || mood === "waiting") return { pet: rouse(pet, rng, anims), cheer: false };
  if (mood === "done" && before === "working") {
    const hop = tap(pet);
    return { pet: hop, cheer: hop !== pet };
  }
  return { pet, cheer: false };
}

/** A rub in petting mode: the pet purrs (`pet`) for a while, or longer if it already was. Not while held, falling, flying, hopping or swimming. */
export function petted(pet, rng, anims = {}) {
  if (["drag", "fall", "fly", "climb", "swim"].includes(pet.state)) return pet;
  if (pet.state === "pet") return { ...pet, left: Math.max(pet.left, PET_TIME) };
  const happy = enter({ ...pet, goal: null, leaving: false }, "pet", rng, anims);
  return { ...happy, left: Math.max(happy.left, PET_TIME) };
}

/**
 * `capy pet emote <name>`: happy purrs as if petted, jump hops, sit and sleep settle the pet where it
 * stands (not while held, falling, flying or swimming), wake gets it up.
 */
export function emote(pet, name, rng, anims = {}) {
  if (name === "happy") return petted(pet, rng, anims);
  if (name === "jump") return tap(pet);
  if (name === "wake") return rouse(pet, rng, anims);
  if ((name === "sit" || name === "sleep") && !["drag", "fall", "fly", "climb", "swim", "land"].includes(pet.state)) {
    return enter({ ...pet, goal: null, leaving: false }, name, rng, anims);
  }
  return pet;
}

/** Center x where the pet stands to eat `goal` with its snout over it, kept on the floor. */
function eatingSpot(pet, floor) {
  return clampCenter(pet.goal.x - pet.goal.dir * SNOUT * pet.w, floor, pet.w);
}

/** Walks towards its food (or resting tile) and starts eating (or curls up) when it gets there. */
function seek(pet, dt, floor, speed, rng, anims) {
  const resting = pet.goal.kind === "rest";
  const aim = resting ? clampCenter(pet.goal.x, floor, pet.w) : eatingSpot(pet, floor);
  const gap = aim - center(pet);
  if (Math.abs(gap) <= speed * dt + 0.5) {
    const at = { ...pet, x: aim - pet.w / 2 };
    // The goal stays while it curls up, so it gets up if the cushion is erased.
    if (resting) return { ...enter(at, "curl", rng, anims), dir: pet.dir };
    return { ...enter(at, "eat", rng, anims), dir: pet.goal.dir };
  }
  const dir = gap > 0 ? 1 : -1;
  return { ...pet, x: pet.x + dir * speed * dt, dir, t: pet.t + dt };
}

/** Horizontal air drag while falling (1/s): `fall` multiplies vx by exp(-AIR_DRAG·dt). */
const AIR_DRAG = 1.2;
/** How high (px) the apex of a jump clears the platform it lands on. */
const JUMP_CLEAR = 12;

/** Where a jump aims on a platform: as close as possible, but well inside it (narrow pillars: their middle). */
function jumpLanding(pet, f) {
  const [lo, hi] = centerRange(f, pet.w);
  const margin = Math.min(12, Math.max(0, (hi - lo) / 2));
  return Math.min(Math.max(center(pet), lo + margin), hi - margin);
}

/**
 * Hops onto a step: the pet is on the new floor at once (`y`), and `drawY` draws it from the old
 * height through a small arc. When the hop ends it goes back to walking with the time it had left.
 */
function climb(pet, x, y, rng, anims) {
  const hop = enter({ ...pet, x }, "climb", rng, anims);
  const left = Math.max(CLIMB_TIME, Number.isFinite(hop.left) ? hop.left : 0);
  return { ...hop, y, dir: pet.dir, left, climb: { from: pet.y, time: left, walkLeft: pet.left, v: pet.v } };
}

/** How far below the surface a swimming pet's feet are drawn (px); the layer clips it at the waterline. */
export const swimSink = (pet) => Math.round(pet.h * SWIM_SINK);

/** The height a pet is drawn at: its feet line, sunk while swimming, or the arc of a hop between steps. */
export function drawY(pet) {
  if (pet.state === "fly") return pet.y + FLY_BOB * Math.sin(pet.t * FLY_BOB_SPEED);
  if (pet.state === "swim") return pet.y + swimSink(pet) + SWIM_BOB * Math.sin(pet.t * SWIM_BOB_SPEED);
  if (pet.state !== "climb" || !pet.climb) return pet.y;
  const k = Math.min(1, Math.max(0, 1 - pet.left / pet.climb.time));
  return pet.y + (pet.climb.from - pet.y) * (1 - k) - CLIMB_ARC * Math.sin(Math.PI * k);
}

/** Moves on along the step while the hop plays; then walks again. */
function climbing(pet, dt, floor, speed) {
  const [lo, hi] = centerRange(floor, pet.w);
  const c = Math.min(Math.max(center(pet) + pet.dir * speed * dt, lo), Math.max(lo, hi));
  const moved = { ...pet, x: c - pet.w / 2, t: pet.t + dt, left: pet.left - dt };
  if (moved.left > 0) return moved;
  return { ...moved, state: "walk", t: 0, v: pet.climb.v, left: pet.climb.walkLeft, climb: null };
}

/**
 * Leaps so the apex clears the platform and the fall lands on `jumpLanding`. The flight time and the
 * initial vx follow `fall`'s exact physics (gravity, then air drag on vx), so it lands where it aims.
 */
function jump(pet, f) {
  const vy = -Math.sqrt(2 * GRAVITY * (pet.y - f.y + JUMP_CLEAR));
  const flight = -vy / GRAVITY + Math.sqrt((2 * JUMP_CLEAR) / GRAVITY);
  const dx = jumpLanding(pet, f) - center(pet);
  const vx = (dx * AIR_DRAG) / (1 - Math.exp(-AIR_DRAG * flight));
  return { ...pet, state: "fall", t: 0, v: 0, vy, vx, dir: vx > 1 ? 1 : vx < -1 ? -1 : pet.dir, leaving: false };
}

/** Follows the pointer while dragged, tracking a smoothed horizontal speed and facing it. */
export function dragTo(pet, x, y, dt) {
  const raw = (x - pet.x) / Math.max(dt, 1 / 240);
  const vx = Math.max(-MAX_THROW, Math.min(MAX_THROW, (pet.vx ?? 0) * 0.5 + raw * 0.5));
  const dir = vx > 40 ? 1 : vx < -40 ? -1 : pet.dir;
  return { ...pet, x, y, vx, dir };
}

/** Releases a dragged pet: it keeps its horizontal speed and falls. */
export const drop = (pet, x, y) => ({ ...pet, x, y, state: "fall", t: 0, v: 0, vy: 0, leaving: false });

/** A click on a resting pet: a small hop. */
export function tap(pet) {
  if (pet.state === "fall" || pet.state === "drag" || pet.state === "fly") return pet;
  return { ...pet, state: "fall", t: 0, v: 0, vx: 0, vy: -HOP_SPEED };
}

/** Damped spring for the tilt, towards `target` degrees. */
function swing(pet, target, dt) {
  const angle = pet.angle ?? 0;
  const av = (pet.av ?? 0) + (SPRING * (target - angle) - DAMPING * (pet.av ?? 0)) * dt;
  const next = angle + av * dt;
  return Math.abs(next) < 0.05 && Math.abs(av) < 0.05 && target === 0 ? { ...pet, angle: 0, av: 0 } : { ...pet, angle: next, av };
}

function dragging(pet, dt) {
  const vx = (pet.vx ?? 0) * Math.exp(-10 * dt);
  const target = Math.max(-MAX_TILT, Math.min(MAX_TILT, vx * TILT_PER_SPEED));
  // Legs paddle faster the faster the pet is moved.
  return swing({ ...pet, vx, t: pet.t + dt * (1 + Math.abs(vx) / 400) }, target, dt);
}

/**
 * Whether a floor catches a falling pet centered at `c`. Platforms catch it a little past their ends
 * (it is then set onto them), since a frame step can carry a jump a few px beyond its aim.
 */
const catches = (floor, w, c) => (floor.tile ? floor.x1 - FOOT <= c && c <= floor.x2 + FOOT : fitsAt(floor, w, c));

function fall(pet, dt, floors, rng, anims) {
  const edge = ground(floors);
  const vy = pet.vy + GRAVITY * dt;
  let vx = (pet.vx ?? 0) * Math.exp(-AIR_DRAG * dt);
  let x = pet.x + vx * dt;
  if (x < edge.x1) [x, vx] = [edge.x1, Math.abs(vx) * 0.5];
  if (x + pet.w > edge.x2) [x, vx] = [edge.x2 - pet.w, -Math.abs(vx) * 0.5];
  const y = pet.y + vy * dt;
  const swung = swing({ ...pet, x, vx, vy, y, t: pet.t + dt }, Math.max(-MAX_TILT, Math.min(MAX_TILT, vx * TILT_PER_SPEED * 0.5)), dt);
  if (vy < 0) return swung;
  // The highest floor crossed during this step (one-way: only while descending, and never the one
  // it is standing level with, so walking off a platform does not catch it again) that catches it.
  const c = x + pet.w / 2;
  const target = floors.find((f) => f.y > pet.y && f.y <= y && catches(f, pet.w, c)) ?? (y >= edge.y ? edge : null);
  if (!target) return swung;
  return enter({ ...swung, x: clampX(x, target, pet.w), y: target.y, vx: 0, vy: 0, leaving: false }, "land", rng, anims);
}

/**
 * Walks along its floor. At the end of a platform it steps onto a neighbor one tile up or down
 * (stairs); otherwise it usually turns around and sometimes walks off.
 */
function walk(pet, dt, floor, speed, rng, floors, anims, swims = false, k = 1) {
  const x = pet.x + pet.dir * speed * dt;
  if (pet.leaving) return { ...pet, x };
  const c = x + pet.w / 2;
  if (within(floor, pet.w, c)) return { ...pet, x };
  if (floor.tile) {
    // The neighbor starts where this platform ends, so look a little past its feet margin.
    // Water is a step only swimmers take: the others keep out of it.
    const stair = floors.find((f) => f !== floor && f.tile && (swims || !f.liquid) && Math.abs(f.y - floor.y) <= STEP * k && f.x1 - 2 * FOOT <= c && c <= f.x2 + 2 * FOOT);
    if (stair) return climb(pet, clampCenter(c, stair, pet.w) - pet.w / 2, stair.y, rng, anims);
    // Only drop onto another platform: tiles are not walls, so walking off towards a wall or the
    // outside of a structure would pass through it and fall out. There it turns around instead.
    const below = floorBelow(floors, { ...pet, x, y: floor.y + EPS * 2 });
    if (below.tile && below !== floor && (swims || !below.liquid) && rng() < WALK_OFF) return { ...pet, x, leaving: true };
  }
  const [lo, hi] = centerRange(floor, pet.w);
  const stop = (c < lo ? lo : Math.max(lo, hi)) - pet.w / 2;
  // A drop ahead (any floor but the window's, whose ends are its walls): sometimes look down first.
  if (floor !== ground(floors) && rng() < PEEK_CHANCE) return { ...enter({ ...pet, x: stop }, "peek", rng, anims), dir: pet.dir };
  return { ...pet, x: stop, dir: c < lo ? 1 : -1 };
}

/** Where a pet that does not swim heads when it falls in: the nearer end of the water. */
const shoreDir = (pet, floor) => (center(pet) - floor.x1 < floor.x2 - center(pet) ? -1 : 1);

/**
 * Swims along the water's surface. Swimmers swim back and forth and sometimes climb out at a shore;
 * the others swim to the shore and climb out there (or jump to a floor in reach), never stopping.
 */
function swimming(pet, dt, floor, speed, rng, floors, anims, swims, k = 1) {
  let p = pet;
  if (p.state !== "swim") {
    const entered = enter({ ...p, goal: null, leaving: false }, "swim", rng, anims);
    p = { ...entered, dir: swims ? p.dir : shoreDir(p, floor), left: swims ? entered.left : Infinity };
  }
  const x = p.x + p.dir * speed * SWIM_SPEED * dt;
  const c = x + p.w / 2;
  if (within(floor, p.w, c)) {
    const aged = { ...p, x, t: p.t + dt, left: p.left - dt };
    if (aged.left > 0) return aged;
    // A pool with no shore at its level: now and then it jumps out to a floor in reach.
    const out = rng() < SWIM_JUMP_OUT ? jumpTarget(aged, floors.filter((f) => !f.liquid), k) : null;
    if (out) return jump({ ...aged, left: 0 }, out);
    return { ...enter(aged, "swim", rng, anims), dir: rng() < SWIM_TURN ? -aged.dir : aged.dir };
  }
  const shore = floors.find((f) => f !== floor && f.tile && !f.liquid && Math.abs(f.y - floor.y) <= STEP * k && f.x1 - 2 * FOOT <= c && c <= f.x2 + 2 * FOOT);
  if (shore && (!swims || rng() < SWIM_EXIT)) {
    const walking = { ...p, state: "walk", v: 0, left: DURATION.walk[0] + rng() * 2 };
    return climb(walking, clampCenter(c, shore, p.w) - p.w / 2, shore.y, rng, anims);
  }
  if (!swims) {
    const target = jumpTarget(p, floors.filter((f) => !f.liquid), k);
    if (target) return jump({ ...p, left: 0 }, target);
  }
  const [lo, hi] = centerRange(floor, p.w);
  return { ...p, x: (c < lo ? lo : Math.max(lo, hi)) - p.w / 2, dir: c < lo ? 1 : -1, t: p.t + dt };
}

function next(pet, rng, anims, floors, food, flies, diet, swims = false, rest = [], mood = null, k = 1) {
  if (pet.state === "eat") return { ...enter(pet, "idle", rng, anims), ate: { c: pet.goal.c, r: pet.goal.r }, goal: null };
  if (pet.state === "peek") return { ...enter(pet, "walk", rng, anims), dir: -pet.dir };
  const busy = mood === "working" || mood === "waiting";
  if (pet.state === "curl") return { ...enter(pet, !busy && rng() < 0.4 ? "sleep" : "idle", rng, anims), goal: null };
  if (flies && pet.state !== "sleep" && pet.state !== "land" && rng() < FLY_CHANCE) return takeOff(pet, floors, rng, anims, swims);
  const active = pet.state === "idle" || pet.state === "walk";
  const looking = (active || pet.state === "sit") && (food.length || rest.length) ? floorOf(floors, pet) : null;
  const floor = looking?.liquid ? null : looking;
  const meal = floor && active && rng() < FOOD_CHANCE ? foodOn(floor, food, pet, diet, k) : null;
  if (meal) {
    const dir = meal.x >= center(pet) ? 1 : -1;
    return { ...enter(pet, "walk", rng, anims), dir, goal: { c: meal.c, r: meal.r, x: meal.x, dir, kind: "food" } };
  }
  if (mood === "working") return rng() < WORKING_WALK ? { ...enter(pet, "walk", rng, anims), dir: rng() < 0.5 ? -1 : 1 } : enter(pet, "idle", rng, anims);
  if (mood === "waiting") return rng() < WAITING_HOP ? { ...pet, state: "fall", t: 0, v: 0, vx: 0, vy: -HOP_SPEED * 0.8 } : enter(pet, "idle", rng, anims);
  const bed = !busy && floor && rest.length && rng() < REST_CHANCE ? restOn(floor, rest, pet, k) : null;
  if (bed) {
    const dir = bed.x >= center(pet) ? 1 : -1;
    return { ...enter(pet, "walk", rng, anims), dir, goal: { c: bed.c, r: bed.r, x: bed.x, dir, kind: "rest" } };
  }
  const roll = rng();
  if (pet.state === "idle") {
    const target = roll < JUMP_UP_CHANCE ? jumpTarget(pet, swims ? floors : floors.filter((f) => !f.liquid), k) : null;
    if (target) return jump(pet, target);
    if (roll < 0.5) return { ...enter(pet, "walk", rng, anims), dir: rng() < 0.5 ? -1 : 1 };
    return enter(pet, roll < 0.75 ? "sit" : "idle", rng, anims);
  }
  if (pet.state === "walk") return enter(pet, roll < 0.3 ? "sit" : "idle", rng, anims);
  if (pet.state === "sit") return enter(pet, roll < 0.4 ? "sleep" : "idle", rng, anims);
  if (pet.state === "sleep") return enter(pet, roll < 0.5 ? "sit" : "idle", rng, anims);
  return enter(pet, "idle", rng, anims);
}

/**
 * Advances a pet by `dt` seconds. `ctx`: { floors, rng, speed (px/s), still (reduced motion), anims,
 * food, flies, diet, swims, rest (resting tiles), mood (its agent's state: working, waiting…) }.
 */
export function step(pet, dt, ctx) {
  const { floors, rng, speed, still, anims = {}, food = [], flies = false, diet = null, swims = false, rest = [], mood = null, scale: k = 1 } = ctx;
  const targets = pet.goal?.kind === "rest" ? rest : food;
  if (pet.goal && (pet.state === "drag" || pet.state === "fall" || !targets.some((f) => sameCell(f, pet.goal)))) {
    // Picked up, fell, or the food (or cushion) is gone (eaten by another pet, erased): forget it.
    const forgot = { ...pet, goal: null };
    return forgot.state === "eat" || forgot.state === "curl" ? enter(forgot, "idle", rng, anims) : step(forgot, dt, ctx);
  }
  if (pet.state === "fly") return flying(pet, dt, speed * FLY_SPEED * (anims.fly?.[pet.v]?.speed ?? 1), floors, rng, anims);
  if (pet.state === "drag") return dragging(pet, dt);
  if (pet.state === "fall") return fall(pet, dt, floors, rng, anims);
  const floor = floorOf(floors, pet);
  if (!floor) return { ...pet, state: "fall", t: 0, v: 0, vy: 0, leaving: false };
  const settled = swing(pet.leaving ? pet : { ...pet, x: clampX(pet.x, floor, pet.w) }, 0, dt);
  // Reduced motion in water: it floats in place (swimming, sunk) instead of sitting on the surface.
  if (still && floor.liquid) return settled.state === "swim" ? settled : { ...enter(settled, "swim", rng, anims), left: Infinity };
  if (still) return settled.state === "sit" ? settled : { ...settled, state: "sit", t: 0, v: 0, goal: null, climb: null };
  if (settled.state === "climb") return climbing(settled, dt, floor, speed * (anims.walk?.[settled.climb?.v ?? 0]?.speed ?? 1));
  if (floor.liquid) return swimming(settled, dt, floor, speed * (anims.swim?.[settled.v]?.speed ?? 1), rng, floors, anims, swims, k);
  if (settled.state === "swim") return { ...enter(settled, "walk", rng, anims), dir: settled.dir };
  const variantSpeed = anims[pet.state]?.[pet.v]?.speed ?? 1;
  if (settled.state === "walk" && settled.goal) return seek(settled, dt, floor, speed * variantSpeed, rng, anims);
  const moved = settled.state === "walk" ? walk(settled, dt, floor, speed * variantSpeed, rng, floors, anims, swims, k) : settled;
  if (moved.leaving) return { ...moved, t: moved.t + dt };
  if (moved.state === "climb") return moved;
  const aged = { ...moved, t: moved.t + dt, left: moved.left - dt };
  return aged.left > 0 ? aged : next(aged, rng, anims, floors, food, flies, diet, swims, rest, mood, k);
}
