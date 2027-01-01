import { buildKeyAction, cycleTile, escapeAction, TOOL_KEYS } from "@/pets/keys.js";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";
import { frameOf, liveUrl, nextRun, parsePetSpec, resizePets, parseStructure, parseTileset, PET_ANIMATIONS, PET_LIMITS, STRUCTURE_LIMITS, TILE_LIMITS } from "@/pets/spec.js";
import { drawY, drop, dragTo, emote, enter, floorBelow, floorsFrom, isMoving, jumpTarget, moodChange, onFloor, petted, pick, rouse, step, swimSink, tap } from "@/pets/behavior.js";
import { petGesture } from "@/pets/petting.js";
import { baseCell, brushCells, cellAt, scaleSpots, worldArea, eraseDrawn, islands, liquidFloors, restSpots, migrateWorld, project, extractStructure, parseStructures, serializeStructures, stampStructure, emptyWorld, erase, foodSpots, GRID, inRect, lineCells, MAX_TILES, moveRegion, normRect, paint, parseWorld, serializeWorld, tileFloors, tileLook } from "@/pets/world.js";
import { emptyHistory, MAX_UNDO, record, redo, undo } from "@/pets/history.js";
import { addPet, linkedEntry, linkPet, MAX_PETS, parsePets, removeLabels, removePet, typedName, renamePet, serializePets } from "@/pets/instances.js";

const SPEC = { id: "capybara", name: "Capibara", sprite: "capybara.svg", frame: [32, 24], animations: { idle: { row: 0, frames: 2, fps: 2 }, walk: { row: 1, frames: 4, fps: 8 } } };
const V = (row, frames, fps, extra = {}) => ({ row, frames, fps, weight: 1, loop: true, speed: 1, ...extra });

/** Deterministic rng that cycles through the given values. */
const seq = (...values) => { let i = 0; return () => values[i++ % values.length]; };

describe("pet spec", () => {
  it("parses a valid entry, namespacing the kind by plugin and filling missing animations with idle", () => {
    const spec = parsePetSpec(SPEC, "pets");
    expect(spec.kind).toBe("pets/capybara");
    expect(spec.url).toBe("capy-plugin://pets/capybara.svg");
    expect([spec.w, spec.h, spec.scale, spec.speed]).toEqual([32, 24, 2, 24]);
    expect(spec.animations.walk).toEqual([V(1, 4, 8)]);
    expect(spec.animations.sleep).toEqual(spec.animations.idle);
    expect(spec.animations.land).toEqual(spec.animations.idle);
  });

  it("accepts a list of variants with weight, loop and speed, dropping the invalid ones", () => {
    const spec = parsePetSpec({ ...SPEC, animations: { idle: [{ row: 0, frames: 8, fps: 10, weight: 3 }, { row: 1, frames: 12, fps: 12, loop: false }, { row: 2, frames: 99 }], walk: [{ row: 3, frames: 8, fps: 12 }, { row: 4, frames: 8, fps: 18, speed: 2 }] } }, "pets");
    expect(spec.animations.idle).toEqual([V(0, 8, 10, { weight: 3 }), V(1, 12, 12, { loop: false })]);
    expect(spec.animations.walk[1].speed).toBe(2);
    const many = parsePetSpec({ ...SPEC, animations: { idle: Array.from({ length: 20 }, (_, i) => ({ row: i, frames: 1 })) } }, "pets");
    expect(many.animations.idle).toHaveLength(PET_LIMITS.maxVariants);
  });

  it("rejects sprites that leave the plugin folder or are not images", () => {
    for (const sprite of ["../x.svg", "/abs.svg", "a/../../b.png", "a\\b.png", "https://x.y/a.png", "capybara.js", ""]) {
      expect(parsePetSpec({ ...SPEC, sprite }, "pets")).toBeNull();
    }
    expect(parsePetSpec({ ...SPEC, sprite: "sprites/capy.png" }, "pets").url).toBe("capy-plugin://pets/sprites/capy.png");
  });

  it("draws a pet with live SVGs (CSS-animated, shown as images) and no sheet", () => {
    const live = { id: "cat", frame: [58, 58], scale: 1, animations: { idle: { svg: "cat/idle.svg", duration: 3.2 }, land: { svg: "cat/land.svg", duration: 0.35, loop: false }, walk: { row: 1, frames: 4 } } };
    const spec = parsePetSpec(live, "pets");
    expect(spec.url).toBeNull();
    expect(spec.animations.idle[0]).toMatchObject({ svg: "capy-plugin://pets/cat/idle.svg", frames: 1, loop: true });
    // A variant that does not loop ends its state after `duration` seconds, as frames / fps does for a sheet.
    const land = spec.animations.land[0];
    expect(land.frames / land.fps).toBeCloseTo(0.35);
    expect([frameOf(land, 0), frameOf(land, 5)]).toEqual([0, 0]);
    // Without a sheet a sprite-row variant cannot be drawn: walk falls back to idle.
    expect(spec.animations.walk).toEqual(spec.animations.idle);
    for (const svg of ["../x.svg", "/abs.svg", "cat/idle.png", "https://x.y/a.svg"]) {
      expect(parsePetSpec({ ...live, animations: { idle: { svg } } }, "pets")).toBeNull();
    }
    expect(parsePetSpec({ ...live, sprite: "../x.svg" }, "pets")).toBeNull();
    expect(parsePetSpec({ ...live, animations: { idle: { svg: "a.svg", duration: 999 } } }, "pets").animations.idle[0].fps).toBeCloseTo(1 / PET_LIMITS.maxDuration);
  });

  it("keeps a build in place when it is edited with pets.size above 1", () => {
    // Bug: at 2× an edit stored the real window as ref, so the next projection moved every tile.
    const area = worldArea(1600, 1000, 2);
    expect(area).toEqual({ w: 800, h: 496 });
    const base = { tiles: new Map([["40,25", "grass"], ["41,25", "grass"]]), ref: { w: 1600, h: 1000 } };
    const shown = project(base, area);
    const edited = { tiles: paint(shown, [{ c: 2, r: 2 }], "grass").tiles, ref: area };
    const again = project(edited, area);
    for (const [k, kind] of shown.tiles) expect(again.tiles.get(k)).toBe(kind);
    expect(again.tiles.get("2,2")).toBe("grass");
    expect(worldArea(1600, 1000)).toEqual({ w: 1600, h: 992 });
  });

  it("grows tile floors and spots with pets.size, keeping their other fields", () => {
    const floors = [{ y: 32, x1: 16, x2: 64, tile: true }];
    expect(scaleSpots(floors, 1)).toBe(floors);
    expect(scaleSpots(floors, 2)).toEqual([{ y: 64, x1: 32, x2: 128, tile: true, x: undefined }]);
    expect(scaleSpots([{ c: 1, r: 2, x: 24, y: 48, category: "fish" }], 1.5)).toEqual([{ c: 1, r: 2, x: 36, y: 72, category: "fish", x1: undefined, x2: undefined }]);
  });

  it("draws every pet bigger with pets.size, with a stride to match", () => {
    const kinds = new Map([["p/a", { kind: "p/a", scale: 1.5, speed: 20, w: 40 }]]);
    expect(resizePets(kinds, 1)).toBe(kinds);
    const big = resizePets(kinds, 2).get("p/a");
    expect([big.scale, big.speed, big.w]).toEqual([3, 40, 40]);
    expect(kinds.get("p/a").scale).toBe(1.5);
  });

  it("restarts a live SVG each time its state is entered, even with the same file", () => {
    let prev = null;
    const runs = [];
    // idle (t grows) → idle again (clock back to 0) → walk → walk variant 1 → still walking.
    for (const pet of [{ state: "idle", v: 0, t: 0 }, { state: "idle", v: 0, t: 2.3 }, { state: "idle", v: 0, t: 0 }, { state: "walk", v: 0, t: 0.1 }, { state: "walk", v: 1, t: 0.1 }, { state: "walk", v: 1, t: 0.5 }]) {
      const run = nextRun(prev, pet);
      runs.push(run);
      prev = { ...pet, run };
    }
    expect(runs).toEqual([0, 0, 1, 2, 3, 3]);
    expect(liveUrl("capy-plugin://pets/cat/yawn.svg", 3)).toBe("capy-plugin://pets/cat/yawn.svg?run=3");
  });

  it("rejects out-of-range frames, ids and a missing idle animation", () => {
    expect(parsePetSpec({ ...SPEC, frame: [PET_LIMITS.minFrame - 1, 24] }, "pets")).toBeNull();
    expect(parsePetSpec({ ...SPEC, frame: [32, PET_LIMITS.maxFrame + 1] }, "pets")).toBeNull();
    expect(parsePetSpec({ ...SPEC, id: "Bad Id" }, "pets")).toBeNull();
    expect(parsePetSpec({ ...SPEC, animations: { walk: SPEC.animations.walk } }, "pets")).toBeNull();
    expect(parsePetSpec({ ...SPEC, animations: { idle: [] } }, "pets")).toBeNull();
    expect(parsePetSpec(null, "pets")).toBeNull();
  });

  it("drops invalid animations and clamps fps, weight, variant speed, scale and speed", () => {
    const spec = parsePetSpec({ ...SPEC, scale: 9, speed: 1000, animations: { ...SPEC.animations, sit: { row: 2, frames: PET_LIMITS.maxFrames + 1, fps: 2 }, sleep: { row: 3, frames: 2, fps: 60, weight: -1, speed: 50, loop: "no" } } }, "pets");
    expect(spec.animations.sit).toEqual(spec.animations.idle);
    expect(spec.animations.sleep).toEqual([V(3, 2, PET_LIMITS.maxFps, { weight: PET_LIMITS.minWeight, speed: PET_LIMITS.maxVariantSpeed })]);
    expect(spec.scale).toBe(PET_LIMITS.maxScale);
    expect(spec.speed).toBe(PET_LIMITS.maxSpeed);
  });

  it("picks the frame from the time spent in the state, holding the last one when it does not loop", () => {
    const anim = V(0, 4, 8);
    expect([frameOf(anim, 0), frameOf(anim, 0.125), frameOf(anim, 0.5), frameOf(anim, 0.6)]).toEqual([0, 1, 0, 0]);
    expect(frameOf({ ...anim, loop: false }, 2)).toBe(3);
  });
});

describe("build mode keys and pet removal", () => {
  it("Esc closes the structures menu or the name field first, else leaves build mode (even with a stamp or selection)", () => {
    expect(escapeAction({ menuOpen: true, naming: "x" })).toBe("menu");
    expect(escapeAction({ naming: "" })).toBe("naming");
    expect(escapeAction({})).toBe("exit");
  });

  it("maps physical keys to builder actions, ignoring modifiers and the name field", () => {
    const k = (code, mods = {}, ctx = {}) => buildKeyAction({ code, ...mods }, ctx);
    expect(k("KeyB")).toEqual({ type: "tool", tool: "pencil" });
    expect(k("KeyE")).toEqual({ type: "tool", tool: "eraser" });
    expect(k("KeyS")).toEqual({ type: "tool", tool: "select" });
    expect(k("KeyT")).toEqual({ type: "structures" });
    expect(k("KeyI")).toEqual({ type: "eyedropper" });
    expect(k("Digit1")).toEqual({ type: "size", size: 1 });
    expect(k("Digit3")).toEqual({ type: "size", size: 3 });
    expect(k("Digit4")).toEqual({ type: "size", size: 5 });
    expect(k("BracketRight")).toEqual({ type: "cycle", delta: 1 });
    expect(k("BracketLeft")).toEqual({ type: "cycle", delta: -1 });
    expect(k("KeyB", { ctrlKey: true })).toBeNull();
    expect(k("KeyB", { altKey: true })).toBeNull();
    expect(k("KeyB", {}, { naming: "" })).toBeNull();
    expect(k("KeyQ")).toBeNull();
    expect(TOOL_KEYS).toEqual({ pencil: "B", eraser: "E", select: "S", structures: "T", eyedropper: "I" });
  });

  it("cycles through the palette and wraps around", () => {
    const list = ["a", "b", "c"];
    expect(cycleTile(list, "a", 1)).toBe("b");
    expect(cycleTile(list, "c", 1)).toBe("a");
    expect(cycleTile(list, "a", -1)).toBe("c");
    expect(cycleTile(list, "gone", 1)).toBe("a");
    expect(cycleTile([], "a", 1)).toBeNull();
  });

  it("names a new pet from what was typed, or leaves it unnamed", () => {
    expect(typedName("  Lola  ")).toBe("Lola");
    expect(typedName("   ")).toBeNull();
    expect(typedName("x".repeat(200)).length).toBeLessThan(200);
    expect(addPet([], { id: "a", kind: "p/cat", name: typedName("Michi") })[0].name).toBe("Michi");
  });

  it("numbers repeated labels in the remove picker", () => {
    const list = [{ kind: "p/cat" }, { kind: "p/cat" }, { kind: "p/capy", name: "Lola" }, { kind: "p/tero" }];
    expect(removeLabels(list, (k) => ({ "p/cat": "Cat", "p/tero": "Tero" })[k])).toEqual(["Cat 1", "Cat 2", "Lola", "Tero"]);
  });
});

describe("plugin names", () => {
  const names = { es: "Gato negro", en: "Black cat" };

  it("picks the UI language from a { es, en } name, then Spanish, then any; plain strings still work", () => {
    expect(parsePetSpec({ ...SPEC, name: names }, "p", "en").name).toBe("Black cat");
    expect(parsePetSpec({ ...SPEC, name: names }, "p", "es").name).toBe("Gato negro");
    expect(parsePetSpec({ ...SPEC, name: { es: "Gato" } }, "p", "en").name).toBe("Gato");
    expect(parsePetSpec({ ...SPEC, name: { fr: "Chat" } }, "p", "en").name).toBe("Chat");
    expect(parsePetSpec({ ...SPEC, name: {} }, "p", "en").name).toBe("capybara");
    expect(parsePetSpec(SPEC, "p", "en").name).toBe("Capibara");
  });

  it("localizes tileset, tile and structure names too", () => {
    const set = parseTileset({ id: "m", name: { es: "Pradera", en: "Meadow" }, sprite: "t.svg", size: 16, tiles: [{ id: "g", name: { es: "Pasto", en: "Grass" }, col: 0, row: 0 }] }, "p", "en");
    expect([set.name, set.tiles[0].name]).toEqual(["Meadow", "Grass"]);
    expect(parseStructure({ id: "h", name: { es: "Casita", en: "Little house" }, tiles: [[0, 0, "m/g"]] }, "p", "en").name).toBe("Little house");
  });
});

describe("pet behavior", () => {
  const bounds = { w: 800, h: 600 };
  const floors = floorsFrom([{ x: 0, y: 0, w: 400, h: 300 }, { x: 400, y: 0, w: 400, h: 600 }], bounds);
  const anims = parsePetSpec({ ...SPEC, animations: { idle: [{ row: 0, frames: 8, fps: 8 }, { row: 1, frames: 12, fps: 12, loop: false, weight: 3 }], walk: [{ row: 2, frames: 8, fps: 12 }, { row: 3, frames: 8, fps: 16, speed: 2 }], land: { row: 4, frames: 5, fps: 20, loop: false } } }, "p").animations;
  const pet = (over = {}) => ({ id: "a", x: 100, y: 600, w: 64, h: 48, dir: 1, state: "idle", t: 0, v: 0, left: 1, vx: 0, vy: 0, angle: 0, av: 0, ...over });
  const ctx = (over = {}) => ({ floors, rng: seq(0.5), speed: 100, still: false, anims, ...over });
  const settle = (p, c = ctx(), n = 400) => { for (let i = 0; i < n && p.state !== "idle"; i++) p = step(p, 1 / 60, c); return p; };

  it("turns card bottoms (inset by the card radius) and the window bottom into floors, the window floor last", () => {
    expect(floors.map((f) => [f.y, f.x1, f.x2])).toEqual([[300, 8, 392], [600, 408, 792], [600, 0, 800]]);
    expect(floorsFrom([{ x: 0, y: 0, w: 10, h: 300 }], bounds)).toHaveLength(1);
    expect(floorBelow(floors, pet({ x: 100, y: 100 }))).toEqual(floors[0]);
    expect(floorBelow(floors, pet({ x: 100, y: 301 }))).toEqual(floors[2]);
    expect(floorBelow(floors, pet({ x: 500, y: 100 }))).toEqual(floors[1]);
    expect(floorBelow(floorsFrom([{ x: 0, y: 0, w: 60, h: 300 }], bounds), pet({ x: 0, y: 100 })).y).toBe(600);
  });

  it("stays whole inside its floor when the layout shrinks it", () => {
    const narrow = floorsFrom([{ x: 0, y: 0, w: 120, h: 300 }], bounds);
    expect(step(pet({ x: 80, y: 300, left: 10 }), 0.01, ctx({ floors: narrow })).x).toBe(120 - 8 - 64);
  });

  it("picks a variant by weight and plays a non-looping one exactly once", () => {
    expect(enter(pet(), "idle", seq(0.1, 0.5), anims).v).toBe(0);
    const once = enter(pet(), "idle", seq(0.9, 0.5), anims);
    expect([once.v, once.left]).toEqual([1, 1]);
    expect(enter(pet(), "land", seq(0.5), anims).left).toBeCloseTo(0.25);
    expect(enter(pet(), "sleep", seq(0), {}).left).toBeGreaterThan(0);
  });

  it("walks along its floor at the variant's speed and turns around at the edges", () => {
    let p = step(pet({ state: "walk", x: 330, y: 300, left: 10 }), 0.1, ctx());
    expect([p.x, p.dir, p.state]).toEqual([392 - 64, -1, "walk"]);
    p = step(pet({ state: "walk", x: 10, y: 300, dir: -1, left: 10 }), 0.1, ctx());
    expect([p.x, p.dir]).toEqual([8, 1]);
    p = step(pet({ state: "walk", v: 1, x: 100, y: 300, left: 10 }), 0.1, ctx());
    expect(p.x).toBe(120);
  });

  it("moves between idle variants, walking, sitting and sleeping when its time runs out", () => {
    expect(step(pet({ left: 0.05 }), 0.1, ctx({ rng: seq(0.1) })).state).toBe("walk");
    expect(step(pet({ left: 0.05 }), 0.1, ctx({ rng: seq(0.6) })).state).toBe("sit");
    expect(step(pet({ left: 0.05 }), 0.1, ctx({ rng: seq(0.9) })).state).toBe("idle");
    expect(step(pet({ state: "sit", left: 0.05 }), 0.1, ctx({ rng: seq(0.1) })).state).toBe("sleep");
    expect(step(pet({ state: "sleep", left: 0.05 }), 0.1, ctx({ rng: seq(0.9) })).state).toBe("idle");
    const walked = step(pet({ state: "walk", left: 0.05 }), 0.1, ctx({ rng: seq(0.5) }));
    expect([walked.state, walked.t]).toEqual(["idle", 0]);
  });

  it("falls when its floor disappears, lands with a squash and then idles", () => {
    let p = step(pet({ x: 100, y: 450 }), 1 / 60, ctx());
    expect(p.state).toBe("fall");
    for (let i = 0; i < 120 && p.state === "fall"; i++) p = step(p, 1 / 60, ctx());
    expect([p.state, p.y]).toEqual(["land", 600]);
    expect(settle(p).state).toBe("idle");
  });

  it("lands inside the window when it was outside after a resize", () => {
    const p = settle(pet({ x: 2000, y: 900, state: "fall" }));
    expect([p.state, p.y, p.x]).toEqual(["idle", 600, 800 - 8 - 64]);
  });

  it("swings while dragged: tilts against the motion, faces it and settles back when it stops", () => {
    let p = pick(pet({ state: "walk" }));
    for (let i = 1; i <= 10; i++) p = step(dragTo(p, 100 + i * 10, 200, 1 / 60), 1 / 60, ctx());
    expect(p.vx).toBeGreaterThan(300);
    expect(p.dir).toBe(1);
    expect(p.angle).toBeGreaterThan(5);
    for (let i = 0; i < 180; i++) p = step(p, 1 / 60, ctx());
    expect(Math.abs(p.angle)).toBeLessThan(1);
    expect(p.state).toBe("drag");
    p = dragTo(p, p.x - 20, 200, 1 / 60);
    expect(p.dir).toBe(-1);
  });

  it("keeps the throw speed when dropped, bounces off the window edge and lands", () => {
    let p = pick(pet({ x: 700, y: 100 }));
    for (let i = 1; i <= 5; i++) p = dragTo(p, 700 + i * 15, 100, 1 / 60);
    p = drop(p, p.x, p.y);
    expect(p.state).toBe("fall");
    expect(p.vx).toBeGreaterThan(0);
    let bounced = false;
    for (let i = 0; i < 200 && p.state === "fall"; i++) { p = step(p, 1 / 60, ctx()); bounced ||= p.vx < 0; }
    expect(bounced).toBe(true);
    expect(p.x).toBeLessThanOrEqual(800 - 64);
    expect([p.state, p.y]).toEqual(["land", 600]);
  });

  it("hops when tapped, but not while in the air", () => {
    const p = tap(pet({ y: 300 }));
    expect([p.state, p.vy < 0]).toEqual(["fall", true]);
    expect(tap(pet({ state: "fall", y: 100 })).vy).toBe(0);
    expect(settle(p).y).toBe(300);
  });

  it("only sits when motion is reduced", () => {
    expect(step(pet({ state: "walk", y: 300, left: 10 }), 0.1, ctx({ still: true }))).toMatchObject({ state: "sit", x: 100, v: 0 });
    expect(step(pet({ state: "sit", y: 300, left: 0.01 }), 0.1, ctx({ still: true })).state).toBe("sit");
  });

  it("knows when it stands on a floor and when it needs smooth frames", () => {
    expect(onFloor(pet({ y: 300 }), floors)).toBe(true);
    expect(onFloor(pet({ y: 299 }), floors)).toBe(false);
    expect(isMoving(pet())).toBe(false);
    expect(isMoving(pet({ state: "walk" }))).toBe(true);
    expect(isMoving(pet({ angle: 4 }))).toBe(true);
  });
});

describe("tilesets", () => {
  const SET = { id: "meadow", name: "Pradera", sprite: "tiles.svg", size: 16, tiles: [{ id: "grass", name: "Pasto", col: 0, row: 0, under: "dirt" }, { id: "dirt", name: "Tierra", col: 1, row: 0 }, { id: "flower", name: "Flor", col: 2, row: 0, solid: false }] };

  it("parses a tileset, namespacing tile kinds and resolving `under`", () => {
    const set = parseTileset(SET, "pets");
    expect(set.url).toBe("capy-plugin://pets/tiles.svg");
    expect(set.tiles.map((t) => [t.kind, t.solid, t.under])).toEqual([["pets/meadow/grass", true, "pets/meadow/dirt"], ["pets/meadow/dirt", true, null], ["pets/meadow/flower", false, null]]);
  });

  it("makes food tiles edible decorations", () => {
    const set = parseTileset({ ...SET, tiles: [{ id: "melon", col: 0, row: 0, food: true }, { id: "rock", col: 1, row: 0 }] }, "pets");
    expect(set.tiles.map((t) => [t.id, t.solid, t.food])).toEqual([["melon", false, true], ["rock", true, false]]);
  });

  it("gives food a category when `food` names one", () => {
    const set = parseTileset({ ...SET, tiles: [{ id: "fish", col: 0, row: 0, food: "fish" }, { id: "any", col: 1, row: 0, food: true }, { id: "bad", col: 2, row: 0, food: "Not Valid" }] }, "pets");
    expect(set.tiles.map((t) => [t.id, t.food, t.category])).toEqual([["fish", true, "fish"], ["any", true, null], ["bad", false, null]]);
  });

  it("rejects bad sprites, sizes and ids, drops bad tiles and unknown `under`", () => {
    expect(parseTileset({ ...SET, sprite: "../t.svg" }, "pets")).toBeNull();
    expect(parseTileset({ ...SET, size: TILE_LIMITS.maxSize + 1 }, "pets")).toBeNull();
    expect(parseTileset({ ...SET, tiles: [] }, "pets")).toBeNull();
    const set = parseTileset({ ...SET, tiles: [{ id: "x", col: -1, row: 0 }, { id: "y", col: 0, row: 0, under: "nope" }] }, "pets");
    expect(set.tiles.map((t) => [t.id, t.under])).toEqual([["y", null]]);
  });
});

describe("tile world", () => {
  const solid = (kind) => kind !== "p/s/flower";

  it("paints, erases and caps the number of tiles", () => {
    let w = paint(emptyWorld(), [{ c: 1, r: 2 }, { c: 2, r: 2 }], "p/s/grass");
    expect(w.tiles.get("1,2")).toBe("p/s/grass");
    w = erase(w, [{ c: 1, r: 2 }]);
    expect([...w.tiles.keys()]).toEqual(["2,2"]);
    const many = Array.from({ length: MAX_TILES + 10 }, (_, i) => ({ c: i % 500, r: Math.floor(i / 500) }));
    expect(paint(emptyWorld(), many, "k").tiles.size).toBe(MAX_TILES);
  });

  it("maps pixels to cells and fills the cells between two pointer samples", () => {
    expect(cellAt(GRID * 3 + 5, GRID * 2 - 1)).toEqual({ c: 3, r: 1 });
    expect(lineCells({ c: 0, r: 0 }, { c: 3, r: 1 })).toEqual([{ c: 0, r: 0 }, { c: 1, r: 0 }, { c: 2, r: 1 }, { c: 3, r: 1 }]);
  });

  it("turns the top faces of solid runs into one-way floors, skipping covered and decorative tiles", () => {
    let w = paint(emptyWorld(), [0, 1, 2, 4].map((c) => ({ c, r: 10 })), "p/s/grass");
    w = paint(w, [{ c: 1, r: 9 }], "p/s/grass");
    w = paint(w, [{ c: 6, r: 10 }], "p/s/flower");
    const floors = tileFloors(w, solid).map((f) => [f.y, f.x1, f.x2]);
    expect(floors).toEqual([[9 * GRID, GRID, 2 * GRID], [10 * GRID, 0, GRID], [10 * GRID, 2 * GRID, 3 * GRID], [10 * GRID, 4 * GRID, 5 * GRID]]);
    expect(tileFloors(w, solid).every((f) => f.tile)).toBe(true);
  });

  it("draws a tile's `under` look when a solid tile sits on top of it", () => {
    const tiles = new Map([["p/s/grass", { solid: true, under: "p/s/dirt" }], ["p/s/dirt", { solid: true, under: null }]]);
    const w = paint(paint(emptyWorld(), [{ c: 0, r: 5 }], "p/s/grass"), [{ c: 0, r: 4 }], "p/s/grass");
    expect([tileLook(w, 0, 4, tiles), tileLook(w, 0, 5, tiles)]).toEqual(["p/s/grass", "p/s/dirt"]);
  });

  it("expands a cell into a square brush, centered and clipped at the origin", () => {
    expect(brushCells({ c: 5, r: 5 }, 1)).toEqual([{ c: 5, r: 5 }]);
    expect(brushCells({ c: 5, r: 5 }, 3)).toHaveLength(9);
    expect(brushCells({ c: 5, r: 5 }, 3)[0]).toEqual({ c: 4, r: 4 });
    expect(brushCells({ c: 0, r: 0 }, 3)).toHaveLength(4);
  });

  it("moves the tiles of a selection, overwriting the destination and dropping what leaves the grid", () => {
    const rect = normRect({ c: 3, r: 2 }, { c: 1, r: 1 });
    expect(rect).toEqual({ c1: 1, r1: 1, c2: 3, r2: 2 });
    expect([inRect(rect, { c: 2, r: 2 }), inRect(rect, { c: 4, r: 2 })]).toEqual([true, false]);
    let w = paint(emptyWorld(), [{ c: 1, r: 1 }, { c: 3, r: 2 }], "a");
    w = paint(w, [{ c: 4, r: 3 }, { c: 9, r: 9 }], "b");
    const moved = moveRegion(w, rect, 1, 1);
    expect([...moved.tiles].sort()).toEqual([["2,2", "a"], ["4,3", "a"], ["9,9", "b"]]);
    expect(moveRegion(w, rect, -2, 0).tiles.has("1,2")).toBe(true);
    expect(moveRegion(w, rect, -2, 0).tiles.size).toBe(3);
  });

  it("lists food tiles with the point a pet eats from and their category", () => {
    const w = paint(paint(emptyWorld(), [{ c: 2, r: 3 }], "p/s/melon"), [{ c: 0, r: 0 }], "p/s/grass");
    const foods = new Map([["p/s/melon", "plant"]]);
    expect(foodSpots(w, (k) => foods.get(k))).toEqual([{ c: 2, r: 3, x: 2.5 * GRID, y: 4 * GRID, category: "plant" }]);
  });

  it("round-trips through JSON and ignores corrupt input", () => {
    const w = paint(emptyWorld(), [{ c: 3, r: 4 }], "p/s/grass");
    expect(parseWorld(serializeWorld(w)).tiles).toEqual(w.tiles);
    expect(parseWorld("{").tiles.size).toBe(0);
    expect(parseWorld(JSON.stringify({ tiles: [[1, 2, "k"], [-1, 0, "k"], ["a", 0, "k"], [1, 1]] })).tiles.size).toBe(1);
  });
});

describe("pets on tiles", () => {
  const bounds = { w: 800, h: 600 };
  const platform = { y: 500, x1: 96, x2: 224, tile: true };
  const floors = floorsFrom([], bounds, [platform]);
  const anims = parsePetSpec(SPEC, "p").animations;
  const pet = (over = {}) => ({ id: "a", x: 120, y: 500, w: 64, h: 48, dir: 1, state: "walk", t: 0, v: 0, left: 10, vx: 0, vy: 0, angle: 0, av: 0, ...over });
  const ctx = (over = {}) => ({ floors, rng: () => 0.9, speed: 100, still: false, anims, ...over });

  it("adds tile floors among the card floors, the window floor still last", () => {
    expect(floors.map((f) => f.y)).toEqual([500, 600]);
  });

  it("usually turns around at a platform edge, sometimes drops onto a lower platform", () => {
    const lower = floorsFrom([], bounds, [platform, { y: 560, x1: 0, x2: 400, tile: true }]);
    expect(step(pet({ x: 170 }), 0.2, ctx({ floors: lower })).dir).toBe(-1);
    let p = step(pet({ x: 170 }), 0.2, ctx({ floors: lower, rng: () => 0.1 }));
    expect(p.leaving).toBe(true);
    for (let i = 0; i < 10 && p.state === "walk"; i++) p = step(p, 0.1, ctx({ floors: lower, rng: () => 0.1 }));
    expect(p.state).toBe("fall");
    for (let i = 0; i < 60 && p.state === "fall"; i++) p = step(p, 1 / 60, ctx({ floors: lower }));
    expect(p.y).toBe(560);
  });

  it("never walks off the outside of a structure or through a wall: it turns around", () => {
    // A basin: floor 96–224 with a pillar on its left whose top is 48 px higher (a wall, not a stair).
    const basin = floorsFrom([], bounds, [{ y: 500, x1: 112, x2: 224, tile: true }, { y: 452, x1: 96, x2: 112, tile: true }]);
    for (const [x, dir] of [[170, 1], [100, -1]]) {
      let p = pet({ x, dir, left: 100 });
      for (let i = 0; i < 60; i++) p = step(p, 0.05, ctx({ floors: basin, rng: () => 0.01 }));
      expect(p.y).toBe(500);
      expect(["walk", "peek"]).toContain(p.state);
    }
    // On top of the pillar, the outside is the window floor: it stays up there too.
    let top = pet({ x: 72, y: 452, dir: -1, left: 100 });
    for (let i = 0; i < 60; i++) top = step(top, 0.05, ctx({ floors: basin, rng: () => 0.01 }));
    expect(top.y === 452 || top.y === 500).toBe(true);
  });

  it("stands on a platform narrower than itself as long as its feet are on it", () => {
    const step2 = { y: 400, x1: 320, x2: 352, tile: true };
    const fl = floorsFrom([], bounds, [step2]);
    const onStep = pet({ x: 304, y: 400, state: "idle", left: 5 });
    expect(onFloor(onStep, fl)).toBe(true);
    expect(step(onStep, 0.1, ctx({ floors: fl })).y).toBe(400);
    expect(onFloor(pet({ x: 340, y: 400 }), fl)).toBe(false);
  });

  it("walks down and up one-tile stairs instead of falling or turning", () => {
    const stairs = floorsFrom([], bounds, [{ y: 400, x1: 0, x2: 96, tile: true }, { y: 416, x1: 96, x2: 192, tile: true }, { y: 400, x1: 192, x2: 288, tile: true }]);
    let p = pet({ x: 40, y: 400, dir: 1, left: 100 });
    const ys = new Set();
    const states = new Set();
    for (let i = 0; i < 40; i++) {
      p = step(p, 0.05, ctx({ floors: stairs, rng: () => 0.9 }));
      ys.add(p.y);
      states.add(p.state);
    }
    expect(p.state).toBe("walk");
    expect([...ys].sort()).toEqual([400, 416]);
    expect(states).toContain("climb");
    expect(p.x + p.w / 2).toBeGreaterThan(192);
  });

  it("climbs a one-tile stair at pets.size 2, where the tile is 32 px tall", () => {
    // Bug: STEP stayed 20 px, so at 2× a one-cell stair was a wall and the pet turned back.
    const big = floorsFrom([], { w: 1200, h: 1000 }, [{ y: 800, x1: 0, x2: 192, tile: true }, { y: 768, x1: 192, x2: 384, tile: true }]);
    const walkTo = (scale) => {
      let p = pet({ x: 80, y: 800, dir: 1, left: 100 });
      for (let i = 0; i < 80; i++) p = step(p, 0.05, ctx({ floors: big, rng: () => 0.9, scale }));
      return p;
    };
    expect(walkTo(2).y).toBe(768);
    expect(walkTo(1).y).toBe(800);
  });

  it("hops up a step: drawn from the old height, through an arc, to the new floor, then keeps walking", () => {
    const stairs = floorsFrom([], bounds, [{ y: 416, x1: 0, x2: 96, tile: true }, { y: 400, x1: 96, x2: 192, tile: true }]);
    let p = pet({ x: 40, y: 416, dir: 1, left: 100 });
    while (p.state === "walk") p = step(p, 0.05, ctx({ floors: stairs, rng: () => 0.9 }));
    expect([p.state, p.y]).toEqual(["climb", 400]);
    expect(isMoving(p)).toBe(true);
    const heights = [drawY(p)];
    while (p.state === "climb") {
      p = step(p, 0.02, ctx({ floors: stairs, rng: () => 0.9 }));
      heights.push(drawY(p));
    }
    expect(heights[0]).toBeCloseTo(416, 0);
    expect(Math.min(...heights)).toBeLessThan(400);
    expect([p.state, drawY(p), p.left]).toEqual(["walk", 400, expect.any(Number)]);
    expect(drawY(pet({ y: 300 }))).toBe(300);
  });

  it("stops at an edge with a drop ahead to look down, then walks back", () => {
    let p = step(pet({ x: 170, dir: 1 }), 0.2, ctx({ rng: () => 0.4 }));
    expect([p.state, p.dir, p.x + p.w / 2]).toEqual(["peek", 1, 220]);
    for (let i = 0; i < 100 && p.state === "peek"; i++) p = step(p, 0.05, ctx({ rng: () => 0.4 }));
    expect([p.state, p.dir, p.y]).toEqual(["walk", -1, 500]);
    // The window floor's ends are walls, not drops: it just turns.
    expect(step(pet({ x: 720, y: 600, dir: 1 }), 0.2, ctx({ rng: () => 0.4 })).state).toBe("walk");
  });

  it("lands a jump onto a one-tile pillar instead of overshooting it and falling outside", () => {
    const basin = floorsFrom([], bounds, [{ y: 500, x1: 112, x2: 224, tile: true }, { y: 452, x1: 96, x2: 112, tile: true }]);
    for (const x of [90, 100, 130]) {
      let p = step(pet({ x, y: 500, state: "idle", left: 0.01 }), 0.02, ctx({ floors: basin, rng: () => 0.05 }));
      expect(p.state).toBe("fall");
      for (let i = 0; i < 120 && p.state === "fall"; i++) p = step(p, 1 / 30, ctx({ floors: basin }));
      expect([p.state, p.y]).toEqual(["land", 452]);
    }
  });

  it("jumps up to a reachable platform and lands on it", () => {
    const below = pet({ x: 100, y: 600, state: "idle", left: 0.01 });
    expect(jumpTarget(below, floors)).toEqual(platform);
    expect(jumpTarget(pet({ x: 600, y: 600 }), floors)).toBeNull();
    let p = step(below, 0.02, ctx({ rng: () => 0.05 }));
    expect([p.state, p.vy < 0]).toEqual(["fall", true]);
    for (let i = 0; i < 120 && p.state === "fall"; i++) p = step(p, 1 / 60, ctx());
    expect(p.y).toBe(500);
  });
});

describe("flying pets", () => {
  const bounds = { w: 800, h: 600 };
  const floors = floorsFrom([{ x: 400, y: 0, w: 300, h: 300 }], bounds, [{ y: 200, x1: 64, x2: 160, tile: true }]);
  const BIRD = { ...SPEC, id: "tero", flies: true, animations: { ...SPEC.animations, fly: { row: 2, frames: 8, fps: 14 } } };
  const anims = parsePetSpec(BIRD, "p").animations;
  const pet = (over = {}) => ({ id: "a", x: 100, y: 600, w: 64, h: 48, dir: 1, state: "idle", t: 0, v: 0, left: 0.01, vx: 0, vy: 0, angle: 0, av: 0, ...over });
  const ctx = (over = {}) => ({ floors, rng: () => 0.2, speed: 30, still: false, anims, flies: true, ...over });

  it("reads `flies` from the manifest; a missing `fly` animation uses idle", () => {
    const bird = parsePetSpec(BIRD, "p");
    expect([bird.flies, bird.animations.fly[0].row]).toEqual([true, 2]);
    expect(parsePetSpec(SPEC, "p").flies).toBe(false);
    expect(parsePetSpec(SPEC, "p").animations.fly).toEqual(parsePetSpec(SPEC, "p").animations.idle);
  });

  it("takes off on a route of points inside the window that ends on a floor, then lands there", () => {
    let p = step(pet(), 0.02, ctx());
    expect(p.state).toBe("fly");
    expect(p.route.length).toBeGreaterThan(0);
    for (const wp of p.route) {
      expect(wp.x).toBeGreaterThanOrEqual(0);
      expect(wp.x + p.w).toBeLessThanOrEqual(bounds.w);
      expect(wp.y).toBeGreaterThanOrEqual(p.h);
      expect(wp.y).toBeLessThanOrEqual(bounds.h);
    }
    expect(p.route.length).toBeGreaterThanOrEqual(3);
    const end = p.route[p.route.length - 1];
    expect(floors.some((f) => f.y === end.y)).toBe(true);
    expect(isMoving(p)).toBe(true);
    // It bobs while flying: drawn a little above or below its path.
    const bob = new Set();
    for (let i = 0; i < 10; i++) {
      p = step(p, 1 / 30, ctx({ rng: () => 0.9 }));
      bob.add(Math.round((drawY(p) - p.y) * 10));
    }
    expect(bob.size).toBeGreaterThan(2);
    for (let i = 0; i < 4000 && p.state === "fly"; i++) p = step(p, 1 / 30, ctx({ rng: () => 0.9 }));
    expect([p.state, p.y]).toEqual(["land", end.y]);
    expect(onFloor(p, floors)).toBe(true);
  });

  it("falls when the floor it was flying to is gone, and pets that cannot fly never take off", () => {
    let p = { ...step(pet(), 0.02, ctx()), route: [{ x: 300, y: 450, land: true }] };
    for (let i = 0; i < 400 && p.state === "fly"; i++) p = step(p, 1 / 30, ctx({ rng: () => 0.9 }));
    expect(p.state).toBe("fall");
    for (let i = 0; i < 50; i++) expect(step(pet(), 0.02, ctx({ flies: false, rng: () => (i % 10) / 10 })).state).not.toBe("fly");
  });

  it("stops flying when picked up", () => {
    const flying = step(pet(), 0.02, ctx());
    const held = pick(flying);
    expect([held.state, held.route]).toEqual(["drag", null]);
    expect(tap(flying)).toBe(flying);
  });
});

describe("structures", () => {
  const world = paint(paint(emptyWorld(), [{ c: 10, r: 5 }, { c: 11, r: 5 }], "p/s/grass"), [{ c: 11, r: 4 }], "p/s/flower");

  it("extracts the tiles of a selection trimmed to their bounding box", () => {
    const s = extractStructure(world, normRect({ c: 8, r: 2 }, { c: 13, r: 7 }));
    expect(s).toEqual({ w: 2, h: 2, tiles: [[0, 1, "p/s/grass"], [1, 1, "p/s/grass"], [1, 0, "p/s/flower"]] });
    expect(extractStructure(world, normRect({ c: 0, r: 0 }, { c: 2, r: 2 }))).toBeNull();
  });

  it("stamps a structure with its bottom-center on a cell, overwriting what is there and clipping at the origin", () => {
    const s = extractStructure(world, normRect({ c: 10, r: 4 }, { c: 11, r: 5 }));
    const stamped = stampStructure(emptyWorld(), s, { c: 20, r: 9 });
    expect([...stamped.tiles].sort()).toEqual([["19,9", "p/s/grass"], ["20,8", "p/s/flower"], ["20,9", "p/s/grass"]]);
    expect(stampStructure(emptyWorld(), s, { c: 0, r: 0 }).tiles.size).toBe(1);
  });

  it("parses plugin structures, resolving tile kinds relative to the plugin and checking limits", () => {
    const s = parseStructure({ id: "house", name: "Casita", tiles: [[0, 0, "meadow/grass"], [1, 0, "other/x/y"], [-1, 0, "meadow/dirt"], [0, 1, 5]] }, "pets");
    expect(s).toMatchObject({ id: "pets/house", name: "Casita", w: 2, h: 1, tiles: [[0, 0, "pets/meadow/grass"], [1, 0, "other/x/y"]] });
    expect(parseStructure({ id: "x", tiles: [] }, "pets")).toBeNull();
    expect(parseStructure({ id: "x", tiles: [[STRUCTURE_LIMITS.maxSize, 0, "a/b"]] }, "pets")).toBeNull();
  });

  it("saves the user's structures and reads them back, skipping corrupt ones", () => {
    const s = { id: "mine-1", name: "Mi casa", ...extractStructure(world, normRect({ c: 10, r: 4 }, { c: 11, r: 5 })) };
    expect(parseStructures(serializeStructures([s]))).toEqual([s]);
    expect(parseStructures("{")).toEqual([]);
    expect(parseStructures(JSON.stringify({ structures: [{ id: "a", name: "A", tiles: "no" }, s] }))).toEqual([s]);
  });
});

describe("build history", () => {
  const w = (n) => paint(emptyWorld(), [{ c: n, r: 0 }], "k");

  it("undoes and redoes whole edits, and a new edit drops what could be redone", () => {
    let h = record(record(emptyHistory(), w(0)), w(1));
    let step1 = undo(h, w(2));
    expect(step1.world).toEqual(w(1));
    const step2 = undo(step1.history, step1.world);
    expect(step2.world).toEqual(w(0));
    expect(undo(step2.history, step2.world)).toBeNull();
    const again = redo(step2.history, step2.world);
    expect(again.world).toEqual(w(1));
    expect(redo(record(again.history, again.world), w(5))).toBeNull();
  });

  it("keeps at most MAX_UNDO steps", () => {
    let h = emptyHistory();
    for (let i = 0; i < MAX_UNDO + 20; i++) h = record(h, w(i));
    expect(h.past).toHaveLength(MAX_UNDO);
    expect(h.past[0]).toEqual(w(20));
  });
});

describe("pets eating", () => {
  const bounds = { w: 800, h: 600 };
  const floors = floorsFrom([], bounds);
  const anims = parsePetSpec({ ...SPEC, animations: { ...SPEC.animations, eat: { row: 0, frames: 2, fps: 4 } } }, "p").animations;
  const melon = { c: 30, r: 36, x: 488, y: 592 };
  const pet = (over = {}) => ({ id: "a", x: 100, y: 600, w: 64, h: 48, dir: 1, state: "idle", t: 0, v: 0, left: 0.01, vx: 0, vy: 0, angle: 0, av: 0, ...over });
  const ctx = (over = {}) => ({ floors, rng: () => 0.1, speed: 100, still: false, anims, food: [melon], ...over });

  it("walks to food on its floor, eats it with its snout over it and reports it eaten", () => {
    let p = step(pet(), 0.02, ctx());
    expect([p.state, p.dir, p.goal?.c]).toEqual(["walk", 1, 30]);
    for (let i = 0; i < 400 && p.state === "walk"; i++) p = step(p, 1 / 30, ctx());
    expect(p.state).toBe("eat");
    expect(p.x + p.w / 2 + 0.42 * p.w).toBeCloseTo(melon.x, 0);
    for (let i = 0; i < 200 && p.state === "eat"; i++) p = step(p, 1 / 30, ctx());
    expect(p.ate).toEqual({ c: 30, r: 36 });
  });

  it("only goes for food in its diet; food without a category is for everyone", () => {
    const veggie = { ...melon, category: "plant" };
    const fish = { c: 10, r: 36, x: 168, y: 592, category: "fish" };
    const cat = (food) => step(pet(), 0.02, ctx({ food, diet: ["fish", "milk"] })).goal;
    expect(cat([veggie])).toBeFalsy();
    expect(cat([veggie, fish])).toMatchObject({ c: 10 });
    expect(cat([{ ...melon, category: null }])).toMatchObject({ c: 30 });
    expect(step(pet(), 0.02, ctx({ food: [veggie] })).goal).toMatchObject({ c: 30 });
    expect(parsePetSpec({ ...SPEC, diet: ["fish", "BAD", "milk"] }, "p").diet).toEqual(["fish", "milk"]);
    expect(parsePetSpec(SPEC, "p").diet).toBeNull();
  });

  it("ignores food on another floor and gives up when the food is gone", () => {
    expect(step(pet(), 0.02, ctx({ food: [{ ...melon, y: 400 }] })).goal).toBeFalsy();
    const going = step(pet(), 0.02, ctx());
    expect(step(going, 0.02, ctx({ food: [] })).goal).toBeFalsy();
  });
});

describe("pet instances", () => {
  it("adds up to MAX_PETS and removes and renames by id", () => {
    let list = [];
    for (let i = 0; i < MAX_PETS + 3; i++) list = addPet(list, { id: `p${i}`, kind: "pets/capybara", x: i });
    expect(list).toHaveLength(MAX_PETS);
    list = renamePet(list, "p1", "  Carpincho  ");
    expect(list[1].name).toBe("Carpincho");
    expect(renamePet(list, "p1", "x".repeat(100))[1].name).toHaveLength(40);
    expect(renamePet(list, "p1", "   ")[1].name).toBeNull();
    expect(removePet(list, "p0").map((p) => p.id)).not.toContain("p0");
  });

  it("round-trips through JSON and keeps kinds that are not loaded", () => {
    const list = addPet(addPet([], { id: "a", kind: "pets/capybara", x: 10, y: 20 }), { id: "b", kind: "mine/dragon", name: "Smaug", x: 5 });
    expect(parsePets(serializePets(list))).toEqual(list);
  });

  it("returns an empty list for corrupt or foreign JSON and skips invalid entries", () => {
    expect(parsePets("{")).toEqual([]);
    expect(parsePets("{\"a\":1}")).toEqual([]);
    expect(parsePets(null)).toEqual([]);
    expect(parsePets(JSON.stringify([{ id: "a", kind: "pets/capybara", x: 1, y: 2 }, { id: 3 }, { id: "c" }]))).toHaveLength(1);
  });
});

describe("pet-creator skill", () => {
  const ROOT = join(import.meta.dirname, "../../..");
  const SCRIPTS = join(ROOT, "skills/pet-creator/scripts");
  const load = () => import(/* @vite-ignore */ pathToFileURL(join(SCRIPTS, "validate.mjs")).href);

  it("draws every built-in pet as self-contained live SVGs that fit their frame", () => {
    const manifest = JSON.parse(readFileSync(join(ROOT, "plugins/pets/plugin.json"), "utf8"));
    for (const pet of manifest.contributes.pets) {
      for (const v of Object.values(pet.animations).flat()) {
        const svg = readFileSync(join(ROOT, "plugins/pets", v.svg), "utf8");
        // The image is the frame: same size, so capy shows it 1:1.
        expect(svg, v.svg).toContain(`width="${pet.frame[0]}" height="${pet.frame[1]}"`);
        expect(svg, v.svg).not.toMatch(/<script|\son\w+=|href="(?!#)|url\((?!#)/);
        // Still frames (reduced motion) show the pet posed: every moving part carries its first pose.
        for (const [, part] of svg.matchAll(/#([\w-]+) \{ animation: k-/g)) expect(svg, `${v.svg} #${part}`).toMatch(new RegExp(`<g id="${part}" transform="`));
      }
    }
  });

  it("validates with the same limits, animations and sprite rules as capy", async () => {
    const v = await load();
    expect(v.LIMITS).toEqual(PET_LIMITS);
    expect(v.ANIMATIONS).toEqual(PET_ANIMATIONS);
    expect(v.TILE_LIMITS).toEqual(TILE_LIMITS);
    expect(v.STRUCTURE_LIMITS).toEqual(STRUCTURE_LIMITS);
    expect(v.checkStructure({ id: "s", tiles: [[0, 0, "meadow/nope"]] }, new Set(["meadow/grass"])).errors.join()).toMatch(/no tile/);
    for (const sprite of ["a.svg", "dir/a.png", "../a.svg", "/a.svg", "a.js", "https://x/a.png", "a\\b.png"]) {
      const ours = parsePetSpec({ ...SPEC, sprite }, "p") !== null;
      expect(v.validSprite(sprite), sprite).toBe(ours);
    }
  });

  it("accepts the built-in pets and catches animations that overflow the sheet or miss their file", async () => {
    const v = await load();
    expect(v.checkPlugin(join(ROOT, "plugins/pets")).errors).toEqual([]);
    const { errors } = v.checkPet({ ...SPEC, sprite: "tiles.svg", animations: { idle: { row: 40, frames: 2, fps: 1 } } }, join(ROOT, "plugins/pets"));
    expect(errors.join()).toMatch(/does not fit/);
    const missing = v.checkPet({ id: "x", frame: [60, 60], animations: { idle: { svg: "nope/idle.svg" } } }, join(ROOT, "plugins/pets"));
    expect(missing.errors.join()).toMatch(/does not exist/);
    const dir = mkdtempSync(join(tmpdir(), "pet-"));
    const live = { id: "x", frame: [60, 60], animations: { idle: { svg: "idle.svg" } } };
    for (const [body, ok] of [['<rect width="4" height="4" fill="url(#g)"/>', true], ["<image xlink:href='https://x.y/a.png'/>", false], ["<foreignObject/>", false], ['<g onload="x()"/>', false]]) {
      writeFileSync(join(dir, "idle.svg"), `<svg xmlns="http://www.w3.org/2000/svg">${body}</svg>`);
      expect(v.checkPet(live, dir).errors.length === 0, body).toBe(ok);
    }
    const bad = v.checkTileset({ id: "t", sprite: "tiles.svg", size: 16, tiles: [{ id: "far", col: 40, row: 0 }] }, join(ROOT, "plugins/pets"));
    expect(bad.errors.join()).toMatch(/does not fit/);
  });

  it("also validates when the skill is run through a link, as the installer leaves it", () => {
    const dir = mkdtempSync(join(tmpdir(), "capy pet link-"));
    symlinkSync(join(SCRIPTS, ".."), join(dir, "pet-creator"));
    writeFileSync(join(dir, "plugin.json"), "{}");
    const run = () => execFileSync(process.execPath, [join(dir, "pet-creator/scripts/validate.mjs"), dir], { encoding: "utf8" });
    expect(run).toThrow(expect.objectContaining({ status: 1, stdout: expect.stringContaining("error") }));
    rmSync(dir, { recursive: true });
  });

  it("can be imported by a program whose first argument is not a file", () => {
    const code = `import(${JSON.stringify(pathToFileURL(join(SCRIPTS, "validate.mjs")).href)}).then((m) => console.log(typeof m.checkPlugin))`;
    expect(execFileSync(process.execPath, ["-e", code, "no-such-file"], { encoding: "utf8" }).trim()).toBe("function");
  });

  it("composes frames into a sheet that validates", async () => {
    const dir = mkdtempSync(join(tmpdir(), "pet-"));
    const plugin = join(dir, "mine");
    execFileSync("mkdir", [plugin]);
    const frame = (n) => { const f = join(dir, `f${n}.svg`); writeFileSync(f, `<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="${n + 4}" height="16"/></svg>`); return f; };
    const out = execFileSync("node", [join(SCRIPTS, "compose.mjs"), "--frame", "16x16", "--out", join(plugin, "cat.svg"), `idle=${frame(1)},${frame(2)}`, `walk=${frame(3)},${frame(4)},${frame(5)}`, `idle=${frame(6)}`], { encoding: "utf8" });
    const block = JSON.parse(out.slice(out.indexOf("{")));
    expect(block.animations.walk).toEqual({ row: 1, frames: 3, fps: 12 });
    expect(block.animations.idle).toEqual([{ row: 0, frames: 2, fps: 8 }, { row: 2, frames: 1, fps: 8 }]);
    writeFileSync(join(plugin, "plugin.json"), JSON.stringify({ id: "mine", contributes: { pets: [{ id: "cat", sprite: "cat.svg", ...block }] } }));
    expect((await load()).checkPlugin(plugin).errors).toEqual([]);
  });
});

describe("world projection on resize", () => {
  const W = (list, ref) => ({ ...paint(emptyWorld(), list.map(([c, r]) => ({ c, r })), "k"), ref });
  const at = (world) => [...world.tiles.keys()].sort();
  const px = (cols, rows) => ({ w: cols * GRID, h: rows * GRID });

  it("groups touching tiles into islands, diagonals included", () => {
    const list = islands(W([[0, 0], [1, 0], [1, 1], [3, 3], [10, 10]]));
    expect(list.map((i) => i.cells.length).sort()).toEqual([1, 1, 3]);
    expect(islands(W([[0, 0], [1, 1]])).length).toBe(1);
    expect(islands(emptyWorld())).toEqual([]);
  });

  it("keeps the world as is at its reference size or without one", () => {
    const w = W([[5, 5]], px(100, 50));
    expect(project(w, px(100, 50))).toBe(w);
    expect(project({ ...w, ref: null }, px(10, 10))).toEqual({ ...w, ref: null });
  });

  it("moves each island whole, keeping its relative position", () => {
    // A 2-wide island at 70 % of the free room (70 of 100 − 2 = 98 → 68.6 ≈ 69/98) keeps its share.
    const w = W([[69, 10], [70, 10], [0, 40]], px(100, 50));
    const out = project(w, px(50, 25));
    expect(at(out)).toEqual(["0,20", "34,5", "35,5"]);
  });

  it("never pushes an island off the window, even one wider than it", () => {
    const wide = W(Array.from({ length: 30 }, (_, c) => [c + 60, 0]), px(100, 10));
    expect(Math.min(...[...project(wide, px(20, 10)).tiles.keys()].map((k) => Number(k.split(",")[0])))).toBe(0);
    const outside = W([[150, 0]], px(100, 10));
    expect(at(project(outside, px(40, 10)))).toEqual(["39,0"]);
  });

  it("goes back to the same place when the window returns to its size", () => {
    const w = W([[69, 10], [70, 10], [3, 40], [90, 2]], px(100, 50));
    const small = project(w, px(33, 21));
    expect(small.tiles.size).toBe(4);
    expect(project(w, px(100, 50)).tiles).toEqual(w.tiles);
  });

  it("moves islands that would run into each other together, keeping their gap", () => {
    // Two 2-row islands one empty row apart (rows 32–33 and 35–36): placed apart they would share a row.
    const w = W([[10, 32], [10, 33], [11, 35], [11, 36], [80, 5]], px(100, 59));
    const out = project(w, px(50, 35));
    const rows = (c) => [...out.tiles.keys()].map((k) => k.split(",").map(Number)).filter(([x]) => x === c).map(([, r]) => r).sort((a, b) => a - b);
    const [top, bottom] = [rows(5), rows(6)];
    expect(out.tiles.size).toBe(5);
    expect(bottom[0] - top[1]).toBe(2);
    expect(project(w, px(100, 59)).tiles).toEqual(w.tiles);
  });

  it("finds the stored cell under a drawn one, so eating food does not re-lay the world", () => {
    const w = W([[69, 10], [70, 10]], px(100, 50));
    expect(baseCell(w, px(50, 25), { c: 35, r: 5 })).toEqual({ c: 70, r: 10 });
    expect(baseCell(w, px(50, 25), { c: 0, r: 0 })).toBeNull();
    expect(baseCell(w, px(100, 50), { c: 69, r: 10 })).toEqual({ c: 69, r: 10 });
  });

  it("eats from the stored world, unless that would move what is drawn", () => {
    const w = W([[10, 10], [11, 10], [12, 10], [80, 40]], px(100, 50));
    const small = px(50, 25);
    const drawn = project(w, small);
    // A tile at the end of an island: only it goes away and the layout keeps its reference size.
    const end = [...drawn.tiles.keys()].map((k) => k.split(",").map(Number)).sort((a, b) => a[0] - b[0])[2];
    const ate = eraseDrawn(w, small, { c: end[0], r: end[1] });
    expect(ate.ref).toEqual(px(100, 50));
    expect(ate.tiles.size).toBe(3);
    // The middle tile splits the island: what is drawn stays put and becomes the stored layout.
    const mid = [...drawn.tiles.keys()].map((k) => k.split(",").map(Number)).sort((a, b) => a[0] - b[0])[1];
    const split = eraseDrawn(w, small, { c: mid[0], r: mid[1] });
    const shown = project(split, small);
    expect([...shown.tiles.keys()].sort()).toEqual([...drawn.tiles.keys()].filter((k) => k !== `${mid[0]},${mid[1]}`).sort());
    expect(eraseDrawn(w, small, { c: 0, r: 0 })).toBe(w);
  });

  it("projects a full world of scattered islands fast enough to follow a resize", () => {
    const cells = Array.from({ length: MAX_TILES }, (_, i) => [(i % 80) * 2, Math.floor(i / 80) * 2]);
    const w = W(cells, px(160, 100));
    const t0 = performance.now();
    for (const cols of [155, 140, 120, 90]) expect(project(w, px(cols, 70)).tiles.size).toBeGreaterThan(0);
    expect((performance.now() - t0) / 4).toBeLessThan(150);
  });

  it("saves the reference size and migrates a v1 world from the panel area", () => {
    const w = W([[1, 2]], px(80, 40));
    const back = parseWorld(serializeWorld(w));
    expect(back.ref).toEqual(px(80, 40));
    expect(parseWorld(JSON.stringify({ version: 2, ref: { w: -1, h: "x" }, tiles: [] })).ref).toBeNull();
    const v1 = parseWorld(JSON.stringify({ version: 1, tiles: [[1, 2, "k"]] }));
    expect(v1.ref).toBeNull();
    const moved = migrateWorld(v1, { x: 40, y: 37 }, px(80, 40));
    expect(at(moved)).toEqual(["3,4"]);
    expect(moved.ref).toEqual(px(80, 40));
  });
});

describe("water, resting and petting", () => {
  const bounds = { w: 800, h: 600 };
  const left = { y: 400, x1: 0, x2: 160, tile: true };
  const pool = { y: 400, x1: 160, x2: 320, tile: true, liquid: true };
  const right = { y: 400, x1: 320, x2: 480, tile: true };
  const floors = floorsFrom([], bounds, [left, pool, right]);
  const anims = parsePetSpec(SPEC, "p").animations;
  const pet = (over = {}) => ({ id: "a", x: 40, y: 400, w: 64, h: 48, dir: 1, state: "walk", t: 0, v: 0, left: 100, vx: 0, vy: 0, angle: 0, av: 0, ...over });
  const ctx = (over = {}) => ({ floors, rng: () => 0.6, speed: 60, still: false, anims, ...over });
  const inPool = (p) => p.y === 400 && p.x + p.w / 2 > pool.x1 + 4 && p.x + p.w / 2 < pool.x2 - 4;
  const run = (p, n, c) => { const seen = []; for (let i = 0; i < n; i++) { p = step(p, 1 / 30, c); seen.push(p); } return seen; };

  it("keeps pets that do not swim out of the water", () => {
    const seen = run(pet(), 300, ctx());
    expect(seen.some(inPool)).toBe(false);
    expect(seen.some((p) => p.state === "swim")).toBe(false);
  });

  it("lets swimmers walk into the water and swim, drawn sunk to the waterline", () => {
    const seen = run(pet(), 300, ctx({ swims: true }));
    const swimming = seen.find((p) => p.state === "swim");
    expect(swimming).toBeTruthy();
    expect(inPool(swimming)).toBe(true);
    expect(drawY(swimming)).toBeGreaterThan(swimming.y);
    expect(swimSink(swimming)).toBeGreaterThan(0);
  });

  it("makes a pet that falls into the water swim to the shore and climb out", () => {
    const seen = run(pet({ x: 208, y: 300, state: "fall", vy: 0 }), 900, ctx());
    expect(seen.some((p) => p.state === "swim")).toBe(true);
    const out = seen.at(-1);
    expect(inPool(out)).toBe(false);
    expect(out.state).not.toBe("swim");
    expect(out.y).toBe(400);
  });

  it("walks to a cushion on its floor and curls up on it", () => {
    const cushion = { c: 6, r: 24, x: 104, y: 400 };
    let p = step(pet({ state: "idle", left: 0.01 }), 0.02, ctx({ rng: () => 0.1, rest: [cushion] }));
    expect(p.goal).toMatchObject({ c: 6, kind: "rest" });
    for (let i = 0; i < 300 && p.state === "walk"; i++) p = step(p, 1 / 30, ctx({ rng: () => 0.1, rest: [cushion] }));
    expect(p.state).toBe("curl");
    expect(p.x + p.w / 2).toBeCloseTo(cushion.x, 0);
    expect(p.left).toBeGreaterThanOrEqual(10);
    expect(isMoving(p)).toBe(false);
  });

  it("gets up when its cushion is erased, and floats in water with reduced motion", () => {
    const cushion = { c: 6, r: 24, x: 104, y: 400 };
    let p = pet({ x: 72, state: "idle", left: 0.01 });
    for (let i = 0; i < 300 && p.state !== "curl"; i++) p = step(p, 1 / 30, ctx({ rng: () => 0.1, rest: [cushion] }));
    expect(p.state).toBe("curl");
    expect(step(p, 1 / 30, ctx({ rest: [] })).state).toBe("idle");
    const floating = step(pet({ x: 208 }), 1 / 30, ctx({ still: true }));
    expect(floating.state).toBe("swim");
    expect(step(floating, 1 / 30, ctx({ still: true })).x).toBe(floating.x);
  });

  it("purrs when petted unless it is held, falling or flying", () => {
    const happy = petted(pet({ state: "idle" }), Math.random, anims);
    expect(happy.state).toBe("pet");
    expect(petted(pet({ state: "drag" }), Math.random, anims).state).toBe("drag");
    expect(petted(pet({ state: "fall" }), Math.random, anims).state).toBe("fall");
    const again = petted({ ...happy, left: 0.1 }, Math.random, anims);
    expect(again.left).toBeGreaterThan(1);
  });

  it("tells a rub (back and forth over the pet) from passing over it", () => {
    const rub = [0, 8, 0, 8, 0].map((x, i) => ({ x, t: i * 80 }));
    expect(petGesture(rub, 400)).toBe(true);
    expect(petGesture([0, 10, 20, 30].map((x, i) => ({ x, t: i * 80 })), 300)).toBe(false);
    expect(petGesture([0, 1, 0, 1, 0].map((x, i) => ({ x, t: i * 80 })), 400)).toBe(false);
    expect(petGesture(rub, 3000)).toBe(false);
  });

  it("reads swimmers, water and resting tiles from the manifest, with fallback animations", () => {
    const spec = parsePetSpec({ ...SPEC, swims: true, animations: { ...SPEC.animations, sleep: { row: 3, frames: 2, fps: 2 }, sit: { row: 4, frames: 2, fps: 2 } } }, "p");
    expect(spec.swims).toBe(true);
    expect(parsePetSpec(SPEC, "p").swims).toBe(false);
    expect(spec.animations.swim[0].row).toBe(1);
    expect(spec.animations.curl[0].row).toBe(3);
    expect(spec.animations.pet[0].row).toBe(4);
    const set = parseTileset({ id: "home", sprite: "t.svg", size: 16, tiles: [{ id: "water", col: 0, row: 0, liquid: true, under: "deep" }, { id: "deep", col: 1, row: 0, liquid: true }, { id: "cushion", col: 2, row: 0, rest: true }] }, "pets");
    expect(set.tiles.map((t) => [t.id, t.solid, t.liquid, t.rest])).toEqual([["water", false, true, false], ["deep", false, true, false], ["cushion", false, false, true]]);
  });

  it("finds the water surface and the resting spots in the world", () => {
    let w = paint(emptyWorld(), [{ c: 2, r: 5 }, { c: 3, r: 5 }, { c: 2, r: 6 }], "w");
    w = paint(w, [{ c: 9, r: 5 }], "cushion");
    expect(liquidFloors(w, (k) => k === "w")).toEqual([{ y: 80, x1: 32, x2: 64, tile: true, liquid: true }]);
    expect(restSpots(w, (k) => k === "cushion")).toEqual([{ c: 9, r: 5, x: 152, y: 96 }]);
    const tiles = new Map([["w", { liquid: true, under: "deep" }]]);
    expect(tileLook(w, 2, 6, tiles)).toBe("deep");
    expect(tileLook(w, 2, 5, tiles)).toBe("w");
  });
});

describe("pets that follow an agent", () => {
  const floors = floorsFrom([], { w: 800, h: 600 });
  const anims = parsePetSpec(SPEC, "p").animations;
  const pet = (over = {}) => ({ id: "a", x: 100, y: 600, w: 64, h: 48, dir: 1, state: "idle", t: 0, v: 0, left: 0.001, vx: 0, vy: 0, angle: 0, av: 0, ...over });
  const after = (p, mood, r) => step(p, 0.01, { floors, rng: () => r, speed: 60, still: false, anims, mood });

  it("keeps moving while its agent works: never sits or sleeps", () => {
    for (const r of [0.05, 0.3, 0.6, 0.9]) {
      for (const state of ["idle", "walk", "sit", "sleep"]) expect(["sit", "sleep"]).not.toContain(after(pet({ state }), "working", r).state);
    }
    expect(after(pet(), "working", 0.1).state).toBe("walk");
  });

  it("hops in place to call the user while its agent waits", () => {
    const hop = after(pet(), "waiting", 0.1);
    expect(hop.state).toBe("fall");
    expect(hop.vy).toBeLessThan(0);
    for (const r of [0.3, 0.6, 0.9]) expect(["sit", "sleep", "walk"]).not.toContain(after(pet({ state: "sit" }), "waiting", r).state);
  });

  it("strips control characters from a pet's name", () => {
    expect(renamePet([{ id: "a", kind: "k", name: null }], "a", "Lo\u001b]0;x\u0007la")[0].name).toBe("Lo ]0;x la");
  });

  it("links one pet per terminal and keeps the link in pets.json", () => {
    const list = [addPet([], { id: "a", kind: "k" })[0], addPet([], { id: "b", kind: "k" })[0]];
    const first = linkPet(list, "a", { host: null, sessionId: 4 });
    const moved = linkPet(first, "b", { host: null, sessionId: 4 });
    expect(moved.map((p) => p.link?.sessionId ?? null)).toEqual([null, 4]);
    expect(linkPet(first, "b", { host: "srv", sessionId: 4 }).map((p) => p.link?.host ?? null)).toEqual([null, "srv"]);
    expect(parsePets(serializePets(first))[0].link).toEqual({ host: null, sessionId: 4, panelId: null });
    expect(linkPet(first, "a", null)[0].link).toBeNull();
  });

  it("wakes up when its agent starts working or asks for the user", () => {
    expect(rouse(pet({ state: "sleep", left: 10 }), Math.random, anims).state).toBe("idle");
    expect(rouse(pet({ state: "curl", goal: { kind: "rest" } }), Math.random, anims).goal).toBeNull();
    const walking = pet({ state: "walk" });
    expect(rouse(walking, Math.random, anims)).toBe(walking);
  });

  it("never curls up or naps while its agent works, even on its way to a cushion", () => {
    const going = pet({ state: "walk", left: 100, goal: { c: 6, r: 37, x: 104, dir: 1, kind: "rest" } });
    expect(rouse(going, Math.random, anims).goal).toBeNull();
    for (const r of [0.05, 0.3, 0.6]) expect(after(pet({ state: "curl" }), "working", r).state).not.toBe("sleep");
    expect(after(pet({ state: "curl" }), null, 0.1).state).toBe("sleep");
  });

  it("reacts once to its agent's state: gets up when it works or waits, hops when it is done", () => {
    const sleeping = pet({ state: "sleep", left: 10 });
    expect(moodChange(sleeping, null, "working", Math.random, anims).pet.state).toBe("idle");
    const done = moodChange(pet(), "working", "done", Math.random, anims);
    expect([done.pet.state, done.cheer]).toEqual(["fall", true]);
    const held = pet({ state: "drag" });
    expect(moodChange(held, "working", "done", Math.random, anims)).toEqual({ pet: held, cheer: false });
    expect(moodChange(sleeping, "waiting", "idle", Math.random, anims).pet).toBe(sleeping);
  });

  it("acts out emotes from capy pet: purrs, hops, settles down and gets up", () => {
    expect(emote(pet(), "happy", Math.random, anims).state).toBe("pet");
    expect(emote(pet(), "jump", Math.random, anims).state).toBe("fall");
    expect(emote(pet({ goal: { kind: "food" } }), "sleep", Math.random, anims)).toMatchObject({ state: "sleep", goal: null });
    expect(emote(pet(), "sit", Math.random, anims).state).toBe("sit");
    expect(emote(pet({ state: "sleep", left: 9 }), "wake", Math.random, anims).state).toBe("idle");
    const held = pet({ state: "drag" });
    expect(emote(held, "sleep", Math.random, anims)).toBe(held);
  });

  it("finds a pet's terminal by panel after the session id changes (recovered terminal, new shell)", () => {
    const entries = [{ panelId: "p1", host: null, sessionId: 90 }, { panelId: "p2", host: null, sessionId: 4 }];
    expect(linkedEntry({ host: null, sessionId: 4, panelId: "p1" }, entries).sessionId).toBe(90);
    expect(linkedEntry({ host: null, sessionId: 4, panelId: null }, entries).panelId).toBe("p2");
    expect(linkedEntry({ host: "srv", sessionId: 4, panelId: null }, entries)).toBeNull();
    expect(linkedEntry(null, entries)).toBeNull();
    expect(parsePets(serializePets(linkPet([{ id: "a", kind: "k" }], "a", { host: null, sessionId: 1, panelId: "p9" })))[0].link.panelId).toBe("p9");
  });

  it("behaves as usual when it follows no agent or the agent is idle", () => {
    for (const mood of [null, "idle", "done"]) expect(after(pet(), mood, 0.6).state).toBe("sit");
  });
});
