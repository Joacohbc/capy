#!/usr/bin/env node
// Assembles separate frames (PNG or SVG, all the same size) into a capy pet sprite sheet (SVG with
// the frames embedded) and prints the matching `animations` block. No dependencies.
//
//   node compose.mjs --frame 32x32 --out cat.svg [--fps walk=6,idle=1] \
//     idle=i1.png,i2.png walk=w1.png,w2.png,w3.png,w4.png sleep=z1.png
//
// Rows follow the order of the arguments. Repeating a name adds a variant (idle=… idle=…), which
// capy picks at random. Frames must face right with the feet on the bottom edge.
import { readFileSync, writeFileSync } from "node:fs";

const DEFAULT_FPS = { idle: 8, walk: 12, sit: 8, sleep: 6, drag: 14, fall: 14, land: 20, eat: 10, peek: 10, fly: 14, climb: 16 };
const MAX_FRAMES = 16;

function usage(message) {
  console.error(`${message}\nusage: node compose.mjs --frame WxH --out sheet.svg [--fps name=n,...] name=f1,f2 [name=...]`);
  process.exit(2);
}

const args = process.argv.slice(2);
let frame;
let out;
let fps = {};
const rows = [];
for (let i = 0; i < args.length; i++) {
  const arg = args[i];
  if (arg === "--frame") frame = args[++i]?.match(/^(\d+)x(\d+)$/)?.slice(1).map(Number);
  else if (arg === "--out") out = args[++i];
  else if (arg === "--fps") fps = Object.fromEntries((args[++i] ?? "").split(",").map((kv) => kv.split("=")).map(([k, v]) => [k, Number(v)]));
  else if (arg.includes("=")) {
    const [name, list] = arg.split("=");
    rows.push({ name, files: list.split(",").filter(Boolean) });
  } else usage(`unknown argument: ${arg}`);
}
if (!frame) usage("--frame WxH is required");
if (!out?.endsWith(".svg")) usage("--out must be an .svg file");
if (!rows.length) usage("give at least idle=...");
if (!rows.some((r) => r.name === "idle")) usage("an idle row is required");

const [w, h] = frame;
const mimeOf = (file) => (file.endsWith(".png") ? "image/png" : file.endsWith(".svg") ? "image/svg+xml" : usage(`not a .png/.svg frame: ${file}`));
const cols = Math.max(...rows.map((r) => r.files.length));
if (cols > MAX_FRAMES) usage(`at most ${MAX_FRAMES} frames per animation`);

const images = rows.flatMap((row, r) =>
  row.files.map((file, c) => {
    const data = readFileSync(file).toString("base64");
    return `<image x="${c * w}" y="${r * h}" width="${w}" height="${h}" preserveAspectRatio="none" href="data:${mimeOf(file)};base64,${data}"/>`;
  }),
);
writeFileSync(out, `<svg xmlns="http://www.w3.org/2000/svg" width="${cols * w}" height="${rows.length * h}" viewBox="0 0 ${cols * w} ${rows.length * h}">\n${images.join("\n")}\n</svg>\n`);

const animations = {};
rows.forEach((row, r) => {
  const variant = { row: r, frames: row.files.length, fps: fps[row.name] ?? DEFAULT_FPS[row.name] ?? 8 };
  const current = animations[row.name];
  animations[row.name] = current === undefined ? variant : [...(Array.isArray(current) ? current : [current]), variant];
});
console.log(`wrote ${out} (${cols * w}×${rows.length * h})`);
console.log(JSON.stringify({ frame: [w, h], animations }, null, 2));
