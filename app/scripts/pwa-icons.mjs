// Draws the icons of the installed web app from the icon of the page: `node scripts/pwa-icons.mjs`.
// The results are committed; run it again only when `public/favicon.svg` changes. Needs `rsvg-convert`.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const svg = readFileSync(at("../public/favicon.svg"), "utf8");
const drawing = svg.slice(svg.indexOf('<g clip-path'), svg.lastIndexOf("</svg>"));
const inner = drawing.slice(drawing.indexOf(">") + 1, drawing.lastIndexOf("</g>")).replace(/<rect[^>]*width="120"[^>]*\/>/, "");

/** Up to the edges: the system cuts its own shape, and only the center is always seen. */
const full = (scale) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><rect width="128" height="128" fill="#18181c"/><g transform="translate(${64 - 64 * scale} ${64 - 64 * scale}) scale(${scale})">${inner}</g></svg>`;

mkdirSync(at("../public/pwa"), { recursive: true });
for (const [name, size, source] of [
  ["icon-192", 192, svg],
  ["icon-512", 512, svg],
  ["maskable-512", 512, full(0.72)],
  ["apple-touch-180", 180, full(0.9)],
]) {
  execFileSync("rsvg-convert", ["-w", String(size), "-h", String(size), "-o", at(`../public/pwa/${name}.png`)], { input: source });
}
