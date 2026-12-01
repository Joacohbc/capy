// Markdown to HTML. Raw HTML keeps only an allowlist of layout tags and attributes (what READMEs
// use: centered paragraphs, sized images, badges); everything else is escaped, because files from
// cloned repos must not run script in the app (.docs/security.md).
import { Marked } from "marked";

const escape = (s) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const SAFE_URL = /^(https?:|mailto:|#|\.{0,2}\/|[^:]*$)/i;

const ALIGN = /^(left|center|right|justify)$/i;
const SIZE = /^\d+%?$/;
const ALLOWED_TAGS = new Set([
  "p", "div", "span", "img", "a", "br", "hr", "b", "strong", "i", "em", "u", "s", "del", "ins", "mark",
  "code", "kbd", "pre", "sub", "sup", "small", "details", "summary", "h1", "h2", "h3", "h4", "h5", "h6",
  "ul", "ol", "li", "table", "thead", "tbody", "tr", "td", "th", "blockquote", "picture", "center",
]);
const VOID_TAGS = new Set(["img", "br", "hr"]);
const ALLOWED_ATTRS = {
  align: (v) => ALIGN.test(v),
  width: (v) => SIZE.test(v),
  height: (v) => SIZE.test(v),
  alt: () => true,
  title: () => true,
  colspan: (v) => /^\d+$/.test(v),
  rowspan: (v) => /^\d+$/.test(v),
  open: () => true,
};
const TAG = /<!--[\s\S]*?(?:-->|$)|<(\/?)([a-zA-Z][a-zA-Z0-9]*)((?:\s+[^\s"'>\/=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))?)*)\s*(\/?)>/g;
const ATTR = /([^\s"'>\/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
const ENTITY = /&(#\d+|#x[0-9a-f]+|[a-z][a-z0-9]*);/gi;

const unescape = (s) => s.replace(/&(amp|lt|gt|quot|#39);/g, (_, e) => ({ amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" })[e]);

/** Escapes text but keeps character references such as &nbsp; intact. */
const escapeText = (s) => s.split(ENTITY).map((part, i) => (i % 2 ? `&${part};` : escape(part))).join("");

function allowedAttrs(tag, raw) {
  const out = [];
  for (const [, name, ...values] of raw.matchAll(ATTR)) {
    const key = name.toLowerCase();
    const value = unescape(values.find((v) => v !== undefined) ?? "");
    if (key === "href" && tag === "a" && SAFE_URL.test(value)) out.push(`href="${escape(value)}"`);
    else if (key === "src" && tag === "img" && SAFE_URL.test(value)) out.push(`data-src="${escape(value)}"`);
    else if (ALLOWED_ATTRS[key]?.(value)) out.push(`${key}="${escape(value)}"`);
  }
  return out.length ? " " + out.join(" ") : "";
}

/** Rebuilds allowlisted tags with allowlisted attributes; other tags and text come out escaped. */
export function sanitizeHtml(html) {
  let out = "";
  let last = 0;
  for (const match of html.matchAll(TAG)) {
    const [whole, closing, rawName = "", attrs = ""] = match;
    out += escapeText(html.slice(last, match.index));
    last = match.index + whole.length;
    const tag = rawName.toLowerCase();
    if (whole.startsWith("<!--")) continue;
    if (!ALLOWED_TAGS.has(tag)) out += escape(whole);
    else if (closing) out += VOID_TAGS.has(tag) ? "" : `</${tag}>`;
    else out += `<${tag}${allowedAttrs(tag, attrs)}>`;
  }
  return out + escapeText(html.slice(last));
}

const marked = new Marked({
  gfm: true,
  renderer: {
    html({ text }) {
      return sanitizeHtml(text);
    },
    link({ href, title, tokens }) {
      const label = this.parser.parseInline(tokens);
      if (!SAFE_URL.test(href)) return label;
      return `<a href="${escape(href)}"${title ? ` title="${escape(title)}"` : ""}>${label}</a>`;
    },
    image({ href, title, text }) {
      if (!SAFE_URL.test(href)) return escape(text);
      return `<img data-src="${escape(href)}" alt="${escape(text)}"${title ? ` title="${escape(title)}"` : ""}>`;
    },
  },
});

export const renderMarkdown = (text) => marked.parse(text);

/** Resolves a link or image path relative to the markdown file's folder. */
export function resolveRelative(base, href) {
  if (/^[a-z]+:/i.test(href) || href.startsWith("#")) return null;
  const clean = decodeURIComponent(href.split("#")[0].split("?")[0]);
  if (!clean) return null;
  const parts = (clean.startsWith("/") ? [] : base.split("/").slice(0, -1)).concat(clean.split("/"));
  const out = [];
  for (const p of parts) {
    if (p === "" || p === ".") continue;
    if (p === "..") out.pop();
    else out.push(p);
  }
  return "/" + out.join("/");
}
