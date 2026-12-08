
// Pet kinds contributed by plugins (`contributes.pets` in plugin.json, .docs/plugins.md §2).
// Validated here because the manifest is user-editable; Rust only passes the entries through.
// skills/pet-creator/scripts/validate.mjs mirrors these rules (pets.test.js keeps them in sync).

import { pluginUrl } from "@/plugins/url.js";

export const PET_LIMITS = {
  minFrame: 8, maxFrame: 128, maxFrames: 16, minFps: 1, maxFps: 24, maxVariants: 8,
  minWeight: 0.01, maxWeight: 100, minVariantSpeed: 0.25, maxVariantSpeed: 4,
  minScale: 1, maxScale: 4, minSpeed: 5, maxSpeed: 80,
  minDuration: 0.1, maxDuration: 30,
};
export const PET_ANIMATIONS = ["idle", "walk", "sit", "sleep", "drag", "fall", "land", "eat", "peek", "fly", "climb", "swim", "curl", "pet"];
/** What a missing animation plays instead (else idle): a hop or a swim keeps the walk cycle, curling up sleeps, being petted sits. */
const FALLBACK = { climb: "walk", swim: "walk", curl: "sleep", pet: "sit" };
export const TILE_LIMITS = { minSize: 8, maxSize: 64, maxTiles: 64 };
export const STRUCTURE_LIMITS = { maxSize: 128, maxTiles: 2000, maxStructures: 50 };

const ID = /^[a-z0-9-]{1,64}$/;
const SPRITE_EXT = /\.(png|svg)$/;
const LIVE_EXT = /\.svg$/;
const SEGMENT = /^[A-Za-z0-9._-]+$/;

const clamp = (value, min, max, fallback) => (typeof value === "number" && Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : fallback);
const isInt = (value, min, max) => Number.isInteger(value) && value >= min && value <= max;
/**
 * A display name from the manifest: a string, or `{ "es": "…", "en": "…" }` like `capy.t(es, en)`
 * for plugin texts (.docs/i18n.md §3). Picks `lang`, then Spanish, then any; else `fallback`.
 */
export function localName(value, lang, fallback) {
  const pick = (v) => (typeof v === "string" && v.trim() ? v.trim().slice(0, 40) : null);
  if (value && typeof value === "object" && !Array.isArray(value)) return pick(value[lang]) ?? pick(value.es) ?? Object.values(value).map(pick).find(Boolean) ?? fallback;
  return pick(value) ?? fallback;
}

const isFood = (value) => value === true || (typeof value === "string" && ID.test(value));

/** A relative path inside the plugin folder: no `..`, no absolute paths, no URLs. */
function validSprite(path) {
  if (typeof path !== "string" || !SPRITE_EXT.test(path)) return false;
  return path.split("/").every((s) => SEGMENT.test(s) && s !== "." && s !== "..");
}

/**
 * A variant is a sprite-sheet row (`row`, `frames`, `fps`) or a live SVG (`svg`, `duration`): an
 * animated SVG (CSS keyframes inside it) shown as an image, so it runs no script and loads nothing
 * else. A live variant has one "frame" lasting `duration` seconds, which is what the behavior uses
 * to end a variant that does not loop.
 */
function parseVariant(raw, pluginId) {
  if (raw && typeof raw.svg === "string") {
    if (!pluginId || !validSprite(raw.svg) || !LIVE_EXT.test(raw.svg)) return null;
    const duration = clamp(raw.duration, PET_LIMITS.minDuration, PET_LIMITS.maxDuration, 1);
    return {
      svg: pluginUrl(pluginId, raw.svg),
      row: 0,
      frames: 1,
      fps: 1 / duration,
      weight: clamp(raw.weight, PET_LIMITS.minWeight, PET_LIMITS.maxWeight, 1),
      loop: raw.loop !== false,
      speed: clamp(raw.speed, PET_LIMITS.minVariantSpeed, PET_LIMITS.maxVariantSpeed, 1),
    };
  }
  if (!raw || !isInt(raw.row, 0, 63) || !isInt(raw.frames, 1, PET_LIMITS.maxFrames)) return null;
  return {
    row: raw.row,
    frames: raw.frames,
    fps: clamp(raw.fps, PET_LIMITS.minFps, PET_LIMITS.maxFps, 4),
    weight: clamp(raw.weight, PET_LIMITS.minWeight, PET_LIMITS.maxWeight, 1),
    // A variant that does not loop plays once and then ends its state (a yawn, a shake).
    loop: raw.loop !== false,
    // Walking speed multiplier (a trot is faster than a stroll).
    speed: clamp(raw.speed, PET_LIMITS.minVariantSpeed, PET_LIMITS.maxVariantSpeed, 1),
  };
}

/** An animation is one variant or a list of them; invalid variants are dropped. */
function parseAnimation(raw, pluginId) {
  const list = Array.isArray(raw) ? raw : raw ? [raw] : [];
  return list.slice(0, PET_LIMITS.maxVariants).map((v) => parseVariant(v, pluginId)).filter(Boolean);
}

/** One `contributes.pets` entry → a pet kind, or null when it is unusable. */
export function parsePetSpec(raw, pluginId, lang = "es") {
  if (!raw || typeof raw !== "object" || !ID.test(raw.id ?? "")) return null;
  // The sheet is needed only by sprite variants: a pet drawn with live SVGs alone has none.
  const sheet = raw.sprite === undefined ? null : validSprite(raw.sprite) ? raw.sprite : false;
  if (sheet === false) return null;
  const [w, h] = Array.isArray(raw.frame) ? raw.frame : [];
  if (!isInt(w, PET_LIMITS.minFrame, PET_LIMITS.maxFrame) || !isInt(h, PET_LIMITS.minFrame, PET_LIMITS.maxFrame)) return null;
  const usable = (variants) => (sheet ? variants : variants.filter((v) => v.svg));
  const idle = usable(parseAnimation(raw.animations?.idle, pluginId));
  if (!idle.length) return null;
  const animations = Object.fromEntries(PET_ANIMATIONS.map((name) => {
    const variants = usable(parseAnimation(raw.animations?.[name], pluginId));
    const fallback = FALLBACK[name] ? usable(parseAnimation(raw.animations?.[FALLBACK[name]], pluginId)) : [];
    return [name, variants.length ? variants : fallback.length ? fallback : idle];
  }));
  return {
    kind: `${pluginId}/${raw.id}`,
    name: localName(raw.name, lang, raw.id),
    url: sheet ? pluginUrl(pluginId, sheet) : null,
    w,
    h,
    scale: clamp(raw.scale, PET_LIMITS.minScale, PET_LIMITS.maxScale, 2),
    speed: clamp(raw.speed, PET_LIMITS.minSpeed, PET_LIMITS.maxSpeed, 24),
    // A flyer sometimes takes off (`fly`) and lands on another floor.
    flies: raw.flies === true,
    // A swimmer walks into water tiles (`swim`); the others keep out and swim back to the shore if they fall in.
    swims: raw.swims === true,
    // Food categories it eats (`food: "<category>"` tiles); null eats every food.
    diet: Array.isArray(raw.diet) ? raw.diet.filter((d) => typeof d === "string" && ID.test(d)).slice(0, 8) : null,
    animations,
  };
}

/**
 * The pets drawn `size` times bigger (the `pets.size` setting): scale and walking speed grow
 * together, so a bigger pet keeps its stride. Size 1 returns the same map.
 */
export function resizePets(kinds, size) {
  if (size === 1) return kinds;
  return new Map([...kinds].map(([kind, spec]) => [kind, { ...spec, scale: spec.scale * size, speed: spec.speed * size }]));
}

/**
 * Counts the times a pet entered a state, from its previous `{ state, v, t, run }`: a new state or
 * variant, or a clock that went back (the same state entered again), starts a new run.
 */
export function nextRun(prev, pet) {
  if (!prev) return 0;
  return prev.state !== pet.state || prev.v !== pet.v || pet.t < prev.t ? prev.run + 1 : prev.run;
}

/**
 * The URL that plays a live SVG from its start: each run gets its own, so the image reloads and its
 * CSS animation restarts even when the same file plays again. Plugin routes ignore the query.
 */
export const liveUrl = (svg, run) => `${svg}?run=${run}`;

/** Frame index of a variant after `t` seconds in its state; one that does not loop holds its last frame. */
export function frameOf(anim, t) {
  const n = Math.floor(t * anim.fps + 1e-9);
  return anim.loop === false ? Math.min(n, anim.frames - 1) : n % anim.frames;
}

/** Seconds until the variant shows its next frame (for scheduling the next redraw). */
export function nextFrameIn(anim, t) {
  if (anim.frames <= 1 || (anim.loop === false && t * anim.fps >= anim.frames - 1)) return Infinity;
  return (Math.floor(t * anim.fps + 1e-9) + 1) / anim.fps - t;
}

/**
 * One `contributes.tiles` entry → a tileset whose tiles have kind `<plugin>/<set>/<tile>`, or null.
 * A tile is solid (a platform) unless `solid: false` (decoration) or `food: true`; `under` names the tile drawn
 * instead when a solid tile sits on top (grass turns into dirt).
 */
export function parseTileset(raw, pluginId, lang = "es") {
  if (!raw || typeof raw !== "object" || !ID.test(raw.id ?? "") || !validSprite(raw.sprite)) return null;
  if (!isInt(raw.size, TILE_LIMITS.minSize, TILE_LIMITS.maxSize)) return null;
  const prefix = `${pluginId}/${raw.id}`;
  const list = (Array.isArray(raw.tiles) ? raw.tiles : []).slice(0, TILE_LIMITS.maxTiles)
    .filter((t) => t && ID.test(t.id ?? "") && isInt(t.col, 0, 63) && isInt(t.row, 0, 63));
  if (!list.length) return null;
  const ids = new Set(list.map((t) => t.id));
  const tiles = list.map((t) => ({
    kind: `${prefix}/${t.id}`,
    id: t.id,
    name: localName(t.name, lang, t.id),
    col: t.col,
    row: t.row,
    // Food is a decoration pets walk to and eat (the tile disappears). `food: "<category>"` limits it
    // to pets whose `diet` lists that category; `food: true` is for every pet.
    solid: t.solid !== false && !isFood(t.food) && t.liquid !== true && t.rest !== true,
    food: isFood(t.food),
    // Water: its surface is a floor only swimmers walk into. A resting tile (cushion, basket) is where pets curl up.
    liquid: t.liquid === true && !isFood(t.food),
    rest: t.rest === true && t.liquid !== true && !isFood(t.food),
    category: typeof t.food === "string" && ID.test(t.food) ? t.food : null,
    under: typeof t.under === "string" && ids.has(t.under) ? `${prefix}/${t.under}` : null,
  }));
  return {
    id: raw.id,
    name: localName(raw.name, lang, raw.id),
    url: pluginUrl(pluginId, raw.sprite),
    size: raw.size,
    tiles,
  };
}

/**
 * Structure tiles `[col, row, kind]` relative to its top-left → normalized `{ w, h, tiles }`, or null.
 * `resolve` turns a kind written in the source into a full one (plugin-relative `set/tile`).
 */
export function parseStructureTiles(list, resolve = (kind) => kind) {
  if (!Array.isArray(list)) return null;
  const tiles = [];
  for (const entry of list.slice(0, STRUCTURE_LIMITS.maxTiles)) {
    if (!Array.isArray(entry)) continue;
    const [c, r, kind] = entry;
    if (!isInt(c, 0, STRUCTURE_LIMITS.maxSize - 1) || !isInt(r, 0, STRUCTURE_LIMITS.maxSize - 1) || typeof kind !== "string" || !kind) {
      if (isInt(c, 0, Infinity) && isInt(r, 0, Infinity) && typeof kind === "string") return null;
      continue;
    }
    tiles.push([c, r, resolve(kind)]);
  }
  if (!tiles.length) return null;
  return { w: Math.max(...tiles.map((t) => t[0])) + 1, h: Math.max(...tiles.map((t) => t[1])) + 1, tiles };
}

/**
 * One `contributes.structures` entry → `{ id: "<plugin>/<id>", name, w, h, tiles }`, or null. Tile kinds
 * are `<tileset>/<tile>` of the same plugin, or a full `<plugin>/<tileset>/<tile>`.
 */
export function parseStructure(raw, pluginId, lang = "es") {
  if (!raw || typeof raw !== "object" || !ID.test(raw.id ?? "")) return null;
  const body = parseStructureTiles(raw.tiles, (kind) => (kind.split("/").length === 2 ? `${pluginId}/${kind}` : kind));
  if (!body) return null;
  const name = localName(raw.name, lang, raw.id);
  return { id: `${pluginId}/${raw.id}`, name, ...body };
}
