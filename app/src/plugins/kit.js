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

/** Material Icon Theme icon by name (e.g. "docker", "claude"). */
export const icon = (name, size = 14) => h("img", { class: "ck-icon", src: `/icons/${name}.svg`, width: size, height: size, alt: "" });

export function meter({ label, value, text = "", tone = null, title = null }) {
  const pct = Math.max(0, Math.min(1, Number(value) || 0));
  const level = tone ?? (pct >= 0.9 ? "danger" : pct >= 0.75 ? "warn" : "ok");
  return h("div", { class: "ck-meter", title },
    h("div", { class: "ck-meter-head" }, h("span", { class: "ck-meter-label" }, label), h("span", { class: "ck-meter-text" }, text)),
    h("div", { class: `ck-meter-bar ${level}` }, h("span", { style: { width: `${(pct * 100).toFixed(1)}%` } })),
  );
}

export function row({ icon: iconEl = null, label, count = null, cells = [], onClick = null, title = null, dim = false, indent = 0 }) {
  return h("div", { class: `ck-row${onClick ? " clickable" : ""}${dim ? " dim" : ""}`, title, onclick: onClick, style: indent ? { paddingLeft: `${8 + indent * 12}px` } : null },
    iconEl,
    h("span", { class: "ck-row-label" }, label),
    count != null && h("span", { class: "ck-row-count" }, count),
    h("span", { class: "ck-row-fill" }),
    ...cells.map((c) => h("span", { class: `ck-row-cell${c.strong ? " strong" : ""}${c.tone ? ` ${c.tone}` : ""}`, style: c.width ? { width: `${c.width}px` } : null }, c.text)),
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
