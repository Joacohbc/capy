// ui-kit for plugins: small DOM builders styled by kit.css and the theme's CSS variables, so
// plugins need no framework and look like the rest of capy.

export function h(tag, attrs = {}, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs ?? {})) {
    if (value == null || value === false) continue;
    if (key === "class") el.className = value;
    else if (key === "style" && typeof value === "object") Object.assign(el.style, value);
    else if (key.startsWith("on") && typeof value === "function") el.addEventListener(key.slice(2).toLowerCase(), value);
    else el.setAttribute(key, value === true ? "" : String(value));
  }
  for (const child of children.flat(Infinity)) {
    if (child == null || child === false) continue;
    el.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return el;
}

/** Replaces an element's content, skipping null/false children. */
export function render(el, ...children) {
  el.replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false).map((c) => (c instanceof Node ? c : document.createTextNode(String(c)))));
}

// Plugins rebuild their DOM on every tick; handing back the same <img> keeps it decoded, so icons
// do not blink while a fresh element reloads (or first fails and falls back). Each plugin gets
// its own cache (see `iconScope`) so one plugin never steals a node another one is showing.
function reuser() {
  const reused = new Map();
  const claimed = new Set();
  return (key, make) => {
    const cached = reused.get(key);
    const el = cached && !claimed.has(cached) ? cached : make();
    if (!cached) {
      if (reused.size > 400) reused.clear();
      reused.set(key, el);
    }
    if (!claimed.size) queueMicrotask(() => claimed.clear());
    claimed.add(el);
    return el;
  };
}

const makeIcon = (name, size) => h("img", { class: "ck-icon", src: `/icons/${name}.svg`, width: size, height: size, alt: "" });

/** `icon` and `appIcon` bound to a private element cache, one per plugin. */
export function iconScope() {
  const reusable = reuser();
  return {
    icon: (name, size = 14) => reusable(`i|${name}|${size}`, () => makeIcon(name, size)),
    appIcon: (program, fallback = "console", size = 16, label = "") => reusable(`a|${program}|${fallback}|${size}|${label}`, () => makeAppIcon(program, fallback, size, label)),
  };
}

/** Material Icon Theme icon by name (e.g. "docker", "claude"). */
export const icon = (name, size = 14) => makeIcon(name, size);

export function meter({ label, value, text = "", tone = null, title = null, icon: iconEl = null }) {
  const pct = Math.max(0, Math.min(1, Number(value) || 0));
  const level = tone ?? (pct >= 0.9 ? "danger" : pct >= 0.75 ? "warn" : "ok");
  return h("div", { class: "ck-meter", title },
    h("div", { class: "ck-meter-head" }, h("span", { class: `ck-meter-label${iconEl ? " with-icon" : ""}` }, iconEl, iconEl ? h("span", { class: "ck-meter-name" }, label) : label), h("span", { class: "ck-meter-text" }, text)),
    h("div", { class: `ck-meter-bar ${level}` }, h("span", { style: { width: `${(pct * 100).toFixed(1)}%` } })),
  );
}

/**
 * A list row. `actions`: small buttons at its end (`{ glyph, title, run }`), shown on hover or
 * focus; a click on one does not trigger the row's own `onClick`.
 */
export function row({ icon: iconEl = null, label, count = null, cells = [], onClick = null, title = null, dim = false, indent = 0, mono = false, active = false, actions = [] }) {
  return h("div", { class: `ck-row${onClick ? " clickable" : ""}${dim ? " dim" : ""}${active ? " active" : ""}`, title, onclick: onClick, style: indent ? { paddingLeft: `${8 + indent * 12}px` } : null },
    iconEl,
    h("span", { class: `ck-row-label${mono ? " mono" : ""}` }, label),
    count != null && h("span", { class: "ck-row-count" }, count),
    h("span", { class: "ck-row-fill" }),
    ...cells.map((c) => h("span", { class: `ck-row-cell${c.strong ? " strong" : ""}${c.tone ? ` ${c.tone}` : ""}`, style: c.width ? { width: `${c.width}px` } : null }, c.text)),
    actions.length > 0 && h("span", { class: "ck-row-acts" }, ...actions.map((a) => h("button", { class: "ck-row-act", type: "button", title: a.title, "aria-label": a.title, onclick: (e) => { e.stopPropagation(); a.run(); } }, glyph(a.glyph, 13)))),
  );
}

export function chip({ text, icon: iconEl = null, onClick = null, title = null, tone = null }) {
  return h("button", { class: `ck-chip${tone ? ` ${tone}` : ""}`, title, onclick: onClick, type: "button" }, iconEl, text);
}

export const chips = (...items) => h("div", { class: "ck-chips" }, ...items);
export const empty = (text) => h("p", { class: "ck-empty" }, text);
export const heading = (text, ...extra) => h("div", { class: "ck-heading" }, h("span", {}, text), ...extra);

export function fmtBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0";
  const units = ["B", "K", "M", "G", "T"];
  let i = 0;
  let n = bytes;
  while (n >= 1024 && i < units.length - 1) { n /= 1024; i++; }
  return `${n >= 10 || i === 0 ? Math.round(n) : n.toFixed(1)}${units[i]}`;
}

export const fmtPct = (value, digits = 0) => `${Number(value || 0).toFixed(digits)}%`;

/** "4h 20m" / "2d 17h" / "35s" until `epochMs`. */
export function fmtUntil(epochMs, now = Date.now()) {
  let s = Math.max(0, Math.round((epochMs - now) / 1000));
  const d = Math.floor(s / 86400); s -= d * 86400;
  const hr = Math.floor(s / 3600); s -= hr * 3600;
  const m = Math.floor(s / 60);
  if (d) return `${d}d ${hr}h`;
  if (hr) return `${hr}h ${m}m`;
  if (m) return `${m}m`;
  return `${s}s`;
}

import capyLogo from "@assets/capy.svg?url";
import { appIconUrl } from "@/plugins/url.js";

const level = (pct) => (pct >= 0.9 ? "danger" : pct >= 0.75 ? "warn" : "ok");

/**
 * Desktop icon of a running program (from installed .desktop entries and the icon theme),
 * falling back to a Material icon name when the system has none.
 */
export const appIcon = (program, fallback = "console", size = 16, label = "") => makeAppIcon(program, fallback, size, label);

function makeAppIcon(program, fallback, size, label) {
  const own = /^capyd?$/.test(program ?? "");
  const src = own ? capyLogo : program ? appIconUrl(program, label) : `/icons/${fallback}.svg`;
  const img = h("img", { class: "ck-icon", width: size, height: size, alt: "", src });
  img.addEventListener("error", () => { if (!img.src.endsWith(`/icons/${fallback}.svg`)) img.src = `/icons/${fallback}.svg`; }, { once: false });
  return img;
}

/** Side-by-side small meters for a one-line summary: [{label, value 0..1, text}]. */
export function miniMeters(items) {
  return h("div", { class: "ck-minis" }, ...items.map((i) => {
    const pct = Math.max(0, Math.min(1, Number(i.value) || 0));
    return h("div", { class: "ck-mini", title: i.title ?? null },
      h("div", { class: "ck-mini-head" }, h("span", {}, i.label), h("span", { class: "ck-mini-text" }, i.text)),
      h("div", { class: `ck-meter-bar ${i.tone ?? level(pct)}` }, h("span", { style: { width: `${(pct * 100).toFixed(1)}%` } })),
    );
  }));
}

/** One summary line: icon/text parts separated by gaps, clipped with ellipsis. */
export const line = (...parts) => h("div", { class: "ck-line" }, ...parts);
export const muted = (text) => h("span", { class: "ck-muted" }, text);
export const strong = (text) => h("span", { class: "ck-strong" }, text);

const GLYPHS = {
  panel: "M3 4h18v16H3zM12 4v16",
  cpu: "M9 3v2M15 3v2M9 19v2M15 19v2M3 9h2M3 15h2M19 9h2M19 15h2M7 5h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM9 9h6v6H9z",
  gauge: "M12 14l4-4M3.3 19a10 10 0 1 1 17.4 0",
  clock: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3 2",
  calendar: "M5 5h14a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM4 10h16M8 3v4M16 3v4",
  share: "M12 3v12M7 8l5-5 5 5M5 14v5a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-5",
  globe: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c2.5 2.7 3.8 5.7 3.8 9s-1.3 6.3-3.8 9c-2.5-2.7-3.8-5.7-3.8-9S9.5 5.7 12 3z",
};

/** Small stroke icon drawn in the theme's text color (cpu, gauge, clock, calendar, globe). */
export function glyph(name, size = 16) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  for (const [k, v] of Object.entries({ viewBox: "0 0 24 24", width: size, height: size, fill: "none", stroke: "currentColor", "stroke-width": 1.8, "stroke-linecap": "round", "stroke-linejoin": "round", class: "ck-glyph" })) svg.setAttribute(k, v);
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", GLYPHS[name] ?? "");
  svg.append(path);
  return svg;
}

/**
 * Icon-rail block: an icon over short value lines. A line is "text" or [label, value, tone?];
 * tone ("warn" | "danger") colors the value.
 */
export function railBox({ icon: iconEl = null, lines = [], tone = null, title = null }) {
  return h("div", { class: `ck-rail${tone ? ` ${tone}` : ""}`, title },
    iconEl,
    lines.length ? h("div", { class: "ck-rail-lines" }, ...lines.map((l) => Array.isArray(l)
      ? h("span", { class: `ck-rail-line${l[2] ? ` ${l[2]}` : ""}` }, h("span", { class: "ck-rail-label" }, l[0]), h("span", { class: "ck-rail-value" }, l[1]))
      : h("span", { class: "ck-rail-line single" }, h("span", { class: "ck-rail-value" }, l)))) : null,
  );
}

/** "warn"/"danger" for a 0..1 share, else null. */
export const toneFor = (share) => (share >= 0.9 ? "danger" : share >= 0.75 ? "warn" : null);

export const tag = (text, tone = null) => h("span", { class: `ck-tag${tone ? ` ${tone}` : ""}` }, text);

/** Tab-like filter buttons: [{id, label, title}] with the active id. */
export function tabs(items, active, onPick) {
  return h("div", { class: "ck-tabs" }, ...items.map((t) => h("button", { type: "button", class: t.id === active ? "on" : null, title: t.title ?? null, onclick: () => onPick(t.id) }, t.label)));
}

export function button({ text, onClick, tone = null, disabled = false, title = null }) {
  return h("button", { type: "button", class: `ck-button${tone ? ` ${tone}` : ""}`, disabled, title, onclick: (e) => { e.stopPropagation(); onClick?.(); } }, text);
}

/** Inline SVG sparkline of values in 0..max. */
export function sparkline(values, { width = 80, height = 14, max = null } = {}) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("width", width);
  svg.setAttribute("height", height);
  svg.setAttribute("class", "ck-spark");
  const top = max ?? Math.max(1, ...values);
  const step = values.length > 1 ? width / (values.length - 1) : width;
  const points = values.map((v, i) => `${(i * step).toFixed(1)},${(height - 1 - (Math.min(v, top) / top) * (height - 2)).toFixed(1)}`).join(" ");
  const line = document.createElementNS(ns, "polyline");
  line.setAttribute("points", points || `0,${height - 1} ${width},${height - 1}`);
  svg.append(line);
  return svg;
}
