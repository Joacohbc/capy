#!/usr/bin/env node
// Validates a capy pet plugin folder: node validate.mjs <plugin-dir>
// Mirrors app/src/pets/spec.js (capy's test suite checks that LIMITS stay in sync) and also
// checks that each animation fits inside the sprite sheet and that every live SVG exists and
// carries no script or external reference. No dependencies.
import { existsSync, readFileSync, realpathSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const LIMITS = {
  minFrame: 8, maxFrame: 128, maxFrames: 16, minFps: 1, maxFps: 24, maxVariants: 8,
  minWeight: 0.01, maxWeight: 100, minVariantSpeed: 0.25, maxVariantSpeed: 4,
  minScale: 1, maxScale: 4, minSpeed: 5, maxSpeed: 80,
  minDuration: 0.1, maxDuration: 30,
};
export const ANIMATIONS = ["idle", "walk", "sit", "sleep", "drag", "fall", "land", "eat", "peek", "fly", "climb", "swim", "curl", "pet"];
/** What a missing animation plays instead (else idle), as in spec.js. */
const FALLBACK = { climb: "walk", swim: "walk", curl: "sleep", pet: "sit" };
export const TILE_LIMITS = { minSize: 8, maxSize: 64, maxTiles: 64 };
export const STRUCTURE_LIMITS = { maxSize: 128, maxTiles: 2000, maxStructures: 50 };
const ID = /^[a-z0-9-]{1,64}$/;
const SEGMENT = /^[A-Za-z0-9._-]+$/;

const isInt = (v, min, max) => Number.isInteger(v) && v >= min && v <= max;
const inRange = (v, min, max) => typeof v === "number" && v >= min && v <= max;

export function validSprite(path) {
  if (typeof path !== "string" || !/\.(png|svg)$/.test(path)) return false;
  return path.split("/").every((s) => SEGMENT.test(s) && s !== "." && s !== "..");
}

/** Width and height of a PNG (IHDR) or SVG (width/height or viewBox), or null. */
export function sheetSize(bytes, path) {
  if (path.endsWith(".png")) {
    if (bytes.length < 24 || bytes.toString("ascii", 12, 16) !== "IHDR") return null;
    return { w: bytes.readUInt32BE(16), h: bytes.readUInt32BE(20) };
  }
  const tag = bytes.toString("utf8").match(/<svg\b[^>]*>/)?.[0] ?? "";
  const attr = (name) => Number.parseFloat(tag.match(new RegExp(`\\b${name}="([\\d.]+)`))?.[1]);
  const box = tag.match(/viewBox="[\d.\-]+[\s,]+[\d.\-]+[\s,]+([\d.]+)[\s,]+([\d.]+)"/);
  const w = attr("width") || Number.parseFloat(box?.[1]);
  const h = attr("height") || Number.parseFloat(box?.[2]);
  return w && h ? { w, h } : null;
}

/** Returns { errors, warnings } for one `contributes.pets` entry. */
export function checkPet(pet, dir) {
  const errors = [];
  const warnings = [];
  const where = `pet «${pet?.id ?? "?"}»`;
  if (!pet || typeof pet !== "object") return { errors: ["entry is not an object"], warnings };
  if (!ID.test(pet.id ?? "")) errors.push(`${where}: id must match [a-z0-9-]{1,64}`);
  if (pet.sprite !== undefined && !validSprite(pet.sprite)) errors.push(`${where}: sprite must be a relative .png/.svg path inside the plugin folder`);
  const [w, h] = Array.isArray(pet.frame) ? pet.frame : [];
  if (!isInt(w, LIMITS.minFrame, LIMITS.maxFrame) || !isInt(h, LIMITS.minFrame, LIMITS.maxFrame)) errors.push(`${where}: frame must be [w, h] integers from ${LIMITS.minFrame} to ${LIMITS.maxFrame}`);
  if (pet.scale !== undefined && !inRange(pet.scale, LIMITS.minScale, LIMITS.maxScale)) warnings.push(`${where}: scale is clamped to ${LIMITS.minScale}–${LIMITS.maxScale}`);
  if (pet.scale !== undefined && !Number.isInteger(pet.scale)) warnings.push(`${where}: a non-integer scale blurs PNG sprites`);
  if (pet.speed !== undefined && !inRange(pet.speed, LIMITS.minSpeed, LIMITS.maxSpeed)) warnings.push(`${where}: speed is clamped to ${LIMITS.minSpeed}–${LIMITS.maxSpeed}`);
  if (pet.diet !== undefined && (!Array.isArray(pet.diet) || pet.diet.some((d) => typeof d !== "string" || !/^[a-z0-9-]{1,64}$/.test(d))))
    warnings.push(`${where}: diet must be a list of food categories ([a-z0-9-]); invalid entries are ignored`);
  if (pet.name && typeof pet.name === "object" && !pet.name.es && !pet.name.en) warnings.push(`${where}: name has neither «es» nor «en»`);
  if (pet.swims !== undefined && typeof pet.swims !== "boolean") warnings.push(`${where}: swims must be true or false`);

  const anims = pet.animations ?? {};
  for (const name of Object.keys(anims)) if (!ANIMATIONS.includes(name)) warnings.push(`${where}: unknown animation «${name}» is ignored`);
  const valid = [];
  const live = [];
  for (const name of ANIMATIONS) {
    if (anims[name] === undefined) {
      if (name === "idle") errors.push(`${where}: animation «idle» is required`);
      else if (FALLBACK[name] && (name !== "swim" || pet.swims === true)) warnings.push(`${where}: no «${name}», it plays «${FALLBACK[name]}»`);
      else if (FALLBACK[name]) continue;
      else if (name !== "fly" || pet.flies === true) warnings.push(`${where}: no «${name}», it falls back to idle`);
      continue;
    }
    const list = Array.isArray(anims[name]) ? anims[name] : [anims[name]];
    if (list.length > LIMITS.maxVariants) warnings.push(`${where}: «${name}» has more than ${LIMITS.maxVariants} variants; the rest are ignored`);
    let good = 0;
    list.slice(0, LIMITS.maxVariants).forEach((a, i) => {
      const label = list.length > 1 ? `«${name}»[${i}]` : `«${name}»`;
      // Shared by both kinds of variant, clamped the same way by spec.js.
      const common = () => {
        if (a.weight !== undefined && !inRange(a.weight, LIMITS.minWeight, LIMITS.maxWeight)) warnings.push(`${where}: ${label} weight is clamped to ${LIMITS.minWeight}–${LIMITS.maxWeight}`);
        if (a.speed !== undefined && !inRange(a.speed, LIMITS.minVariantSpeed, LIMITS.maxVariantSpeed)) warnings.push(`${where}: ${label} speed is clamped to ${LIMITS.minVariantSpeed}–${LIMITS.maxVariantSpeed}`);
        if (a.loop !== undefined && typeof a.loop !== "boolean") warnings.push(`${where}: ${label} loop must be true or false`);
      };
      if (typeof a?.svg === "string") {
        if (!validSprite(a.svg) || !a.svg.endsWith(".svg")) {
          warnings.push(`${where}: ${label} svg must be a relative .svg path inside the plugin folder; it is ignored`);
          return;
        }
        if (a.duration !== undefined && typeof a.duration !== "number") warnings.push(`${where}: ${label} duration is not a number; it lasts 1 s`);
        else if (a.duration !== undefined && !inRange(a.duration, LIMITS.minDuration, LIMITS.maxDuration)) warnings.push(`${where}: ${label} duration is clamped to ${LIMITS.minDuration}–${LIMITS.maxDuration} s`);
        if (a.loop === false && a.duration === undefined) warnings.push(`${where}: ${label} plays once but has no duration; it lasts 1 s`);
        common();
        good++;
        live.push([label, a]);
        return;
      }
      if (pet.sprite === undefined) {
        warnings.push(`${where}: ${label} is a sheet row but the pet has no sprite; it is ignored`);
        return;
      }
      if (!isInt(a?.row, 0, 63) || !isInt(a?.frames, 1, LIMITS.maxFrames)) {
        warnings.push(`${where}: ${label} needs integer row 0–63 and frames 1–${LIMITS.maxFrames}; it is ignored`);
        return;
      }
      if (a.fps !== undefined && !inRange(a.fps, LIMITS.minFps, LIMITS.maxFps)) warnings.push(`${where}: ${label} fps is clamped to ${LIMITS.minFps}–${LIMITS.maxFps}`);
      common();
      good++;
      valid.push([label, a]);
    });
    if (!good) (name === "idle" ? errors : warnings).push(`${where}: «${name}» has no valid variant${name === "idle" ? "" : "; it falls back to idle"}`);
  }

  if (errors.length || !dir) return { errors, warnings };
  for (const [label, a] of live) {
    const file = join(dir, a.svg);
    if (!existsSync(file)) {
      errors.push(`${where}: ${label} ${a.svg} does not exist`);
      continue;
    }
    const text = readFileSync(file, "utf8");
    // A lint, not a security boundary: shown as an image, capy runs no script and loads nothing else
    // anyway, but a pet that needs them would look broken there.
    if (/<script\b|<foreignObject\b|<iframe\b|<object\b|<embed\b|\son[a-z]+\s*=|(?:xlink:)?(?:href|src)\s*=\s*["'](?!#)|url\(\s*['"]?(?!#)|@import/i.test(text))
      errors.push(`${where}: ${label} ${a.svg} has a script, embedded content or an external reference, which capy does not run or load`);
  }
  if (pet.sprite === undefined) return { errors, warnings };
  const file = join(dir, pet.sprite);
  if (!existsSync(file)) return { errors: [...errors, `${where}: sprite ${pet.sprite} does not exist`], warnings };
  const size = sheetSize(readFileSync(file), pet.sprite);
  if (!size) return { errors, warnings: [...warnings, `${where}: cannot read the size of ${pet.sprite}; fit not checked`] };
  for (const [label, a] of valid) {
    if (a.frames * w > size.w || (a.row + 1) * h > size.h) errors.push(`${where}: ${label} (row ${a.row}, ${a.frames} frames of ${w}×${h}) does not fit in the ${size.w}×${size.h} sheet`);
  }
  return { errors, warnings };
}

/** Returns { errors, warnings } for one `contributes.tiles` entry. */
export function checkTileset(set, dir) {
  const errors = [];
  const warnings = [];
  const where = `tileset «${set?.id ?? "?"}»`;
  if (!set || typeof set !== "object") return { errors: ["tileset is not an object"], warnings };
  if (!ID.test(set.id ?? "")) errors.push(`${where}: id must match [a-z0-9-]{1,64}`);
  if (!validSprite(set.sprite)) errors.push(`${where}: sprite must be a relative .png/.svg path inside the plugin folder`);
  if (!isInt(set.size, TILE_LIMITS.minSize, TILE_LIMITS.maxSize)) errors.push(`${where}: size must be an integer from ${TILE_LIMITS.minSize} to ${TILE_LIMITS.maxSize}`);
  const tiles = Array.isArray(set.tiles) ? set.tiles : [];
  if (tiles.length > TILE_LIMITS.maxTiles) warnings.push(`${where}: more than ${TILE_LIMITS.maxTiles} tiles; the rest are ignored`);
  const valid = tiles.slice(0, TILE_LIMITS.maxTiles).filter((t, i) => {
    const ok = t && ID.test(t.id ?? "") && isInt(t.col, 0, 63) && isInt(t.row, 0, 63);
    if (!ok) warnings.push(`${where}: tile ${i} needs an id [a-z0-9-] and integer col/row 0–63; it is ignored`);
    return ok;
  });
  if (!valid.length) errors.push(`${where}: no valid tile`);
  const ids = new Set();
  for (const t of valid) {
    if (ids.has(t.id)) errors.push(`${where}: tile id «${t.id}» is repeated`);
    ids.add(t.id);
  }
  for (const t of valid) if (typeof t.food === "string" && !/^[a-z0-9-]{1,64}$/.test(t.food)) warnings.push(`${where}: «${t.id}».food must be true or a category ([a-z0-9-]); it is not food`);
  for (const t of valid) if (t.under !== undefined && !ids.has(t.under)) warnings.push(`${where}: «${t.id}».under names no tile of this set; it is ignored`);
  for (const t of valid) if (t.liquid === true && t.food !== undefined && t.food !== false) warnings.push(`${where}: «${t.id}» is food and liquid; it is only food`);
  for (const t of valid) if (t.rest === true && (t.liquid === true || (t.food !== undefined && t.food !== false))) warnings.push(`${where}: «${t.id}».rest is ignored on food or liquid tiles`);
  if (errors.length || !dir) return { errors, warnings };
  const file = join(dir, set.sprite);
  if (!existsSync(file)) return { errors: [`${where}: sprite ${set.sprite} does not exist`], warnings };
  const size = sheetSize(readFileSync(file), set.sprite);
  if (!size) return { errors, warnings: [...warnings, `${where}: cannot read the size of ${set.sprite}; fit not checked`] };
  for (const t of valid) {
    if ((t.col + 1) * set.size > size.w || (t.row + 1) * set.size > size.h) errors.push(`${where}: tile «${t.id}» (col ${t.col}, row ${t.row}) does not fit in the ${size.w}×${size.h} sheet`);
  }
  return { errors, warnings };
}

/** Returns { errors, warnings } for one `contributes.structures` entry; `kinds` are the plugin's `<set>/<tile>` ids. */
export function checkStructure(structure, kinds) {
  const errors = [];
  const where = `structure «${structure?.id ?? "?"}»`;
  if (!structure || typeof structure !== "object") return { errors: ["structure is not an object"], warnings: [] };
  if (!ID.test(structure.id ?? "")) errors.push(`${where}: id must match [a-z0-9-]{1,64}`);
  const tiles = Array.isArray(structure.tiles) ? structure.tiles : [];
  if (!tiles.length) errors.push(`${where}: tiles must be a non-empty array of [col, row, "<set>/<tile>"]`);
  if (tiles.length > STRUCTURE_LIMITS.maxTiles) errors.push(`${where}: more than ${STRUCTURE_LIMITS.maxTiles} tiles`);
  for (const [i, t] of tiles.entries()) {
    const [c, r, kind] = Array.isArray(t) ? t : [];
    if (!isInt(c, 0, STRUCTURE_LIMITS.maxSize - 1) || !isInt(r, 0, STRUCTURE_LIMITS.maxSize - 1)) errors.push(`${where}: tile ${i} needs col/row from 0 to ${STRUCTURE_LIMITS.maxSize - 1}`);
    else if (typeof kind !== "string" || (kind.split("/").length === 2 && !kinds.has(kind))) errors.push(`${where}: tile ${i} names «${kind}», which is no tile of this plugin`);
  }
  return { errors, warnings: [] };
}

export function checkPlugin(dir) {
  const errors = [];
  const warnings = [];
  const manifestPath = join(dir, "plugin.json");
  if (!existsSync(manifestPath)) return { errors: [`${manifestPath} not found`], warnings };
  let manifest;
  try {
    manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
  } catch (e) {
    return { errors: [`plugin.json is not valid JSON: ${e.message}`], warnings };
  }
  if (!ID.test(manifest.id ?? "")) errors.push("plugin id must match [a-z0-9-]{1,64}");
  if (manifest.id !== basename(resolve(dir))) errors.push(`plugin id «${manifest.id}» must equal the folder name «${basename(resolve(dir))}»`);
  const pets = manifest.contributes?.pets;
  const tilesets = manifest.contributes?.tiles;
  if (!(Array.isArray(pets) && pets.length) && !(Array.isArray(tilesets) && tilesets.length)) errors.push("contributes.pets or contributes.tiles must be a non-empty array");
  const kinds = new Set((Array.isArray(tilesets) ? tilesets : []).flatMap((set) => (Array.isArray(set?.tiles) ? set.tiles.map((tile) => `${set.id}/${tile?.id}`) : [])));
  const structures = manifest.contributes?.structures;
  for (const structure of Array.isArray(structures) ? structures : []) errors.push(...checkStructure(structure, kinds).errors);
  for (const set of Array.isArray(tilesets) ? tilesets : []) {
    const r = checkTileset(set, dir);
    errors.push(...r.errors);
    warnings.push(...r.warnings);
  }
  const seen = new Set();
  for (const pet of pets ?? []) {
    if (seen.has(pet?.id)) errors.push(`pet id «${pet.id}» is repeated`);
    seen.add(pet?.id);
    const r = checkPet(pet, dir);
    errors.push(...r.errors);
    warnings.push(...r.warnings);
  }
  return { errors, warnings };
}

// The skill is usually run through a link, which argv keeps and import.meta does not.
if (existsSync(process.argv[1] ?? "") && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const dir = process.argv[2];
  if (!dir) {
    console.error("usage: node validate.mjs <plugin-dir>");
    process.exit(2);
  }
  const { errors, warnings } = checkPlugin(dir);
  for (const w of warnings) console.log(`warning: ${w}`);
  for (const e of errors) console.log(`error: ${e}`);
  console.log(errors.length ? `✗ ${errors.length} error(s)` : "✓ valid pet/tile plugin");
  process.exit(errors.length ? 1 : 0);
}
