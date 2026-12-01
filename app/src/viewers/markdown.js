// Markdown to HTML with raw HTML escaped: files from cloned repos must not run script in the app.
import { Marked } from "marked";

const escape = (s) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const SAFE_URL = /^(https?:|mailto:|#|\.{0,2}\/|[^:]*$)/i;

const marked = new Marked({
  gfm: true,
  renderer: {
    html({ text }) {
      return escape(text);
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
