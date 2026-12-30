// Markdown to HTML. Raw HTML keeps only an allowlist of layout tags and attributes (what READMEs
// use: centered paragraphs, sized images, badges); everything else is escaped, because files from
// cloned repos must not run script in the app (.docs/security.md).
import { Marked } from "marked";

export const MAX_MERMAID = 30;
export const MAX_MERMAID_CHARS = 32_768;
export const MIN_DIAGRAM_ZOOM = 0.25;
export const MAX_DIAGRAM_ZOOM = 4;

const escape = (s) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const SAFE_URL = /^(https?:|mailto:|#|\.{0,2}\/|[^:]*$)/i;

const ALIGN = /^(left|center|right|justify)$/i;
const SIZE = /^\d+%?$/;
const ALLOWED_TAGS = new Set([
  "p", "div", "span", "img", "a", "br", "hr", "b", "strong", "i", "em", "u", "s", "del", "ins", "mark",
  "code", "kbd", "pre", "sub", "sup", "small", "details", "summary", "h1", "h2", "h3", "h4", "h5", "h6",
  "ul", "ol", "li", "table", "thead", "tbody", "tr", "td", "th", "blockquote", "picture", "center",
]);
const VOID_TAGS = new Set(["img", "br", "hr", "input"]);
const GITHUB_EXTRA_TAGS = new Set(["section", "input", "dl", "dt", "dd", "abbr", "var", "samp", "q", "figure", "figcaption"]);
const GITHUB_STRIP_BLOCK = /<(script|style|iframe|object|embed|svg)\b[^>]*>[\s\S]*?<\/\1>/gi;
const GITHUB_SAFE_ID = /^[A-Za-z0-9_.:-]+$/;
const GITHUB_SAFE_LANG = /^[a-z0-9_+-]+$/i;
const GITHUB_SAFE_CLASS = /^(?:markdown-[a-z0-9-]+|heading-element|anchor|highlight(?:-[a-z0-9-]+)?|pl-[a-z0-9-]+|contains-task-list|task-list-item(?:-checkbox)?|footnotes|sr-only|issue-link|notranslate|code-block|mermaid-block|language-[a-z0-9-]+)$/i;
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
const ALERT_RE = /^\s*<p>\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\](?:<br\s*\/?>|\n)?/i;
const DEFAULT_ALERT_LABELS = { note: "Note", tip: "Tip", important: "Important", warning: "Warning", caution: "Caution" };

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

function githubAllowedAttrs(tag, raw) {
  if (tag === "input") {
    let isCheckbox = false;
    let checked = false;
    for (const [, name, ...values] of raw.matchAll(ATTR)) {
      const key = name.toLowerCase();
      const value = unescape(values.find((v) => v !== undefined) ?? "");
      if (key === "type" && value.toLowerCase() === "checkbox") isCheckbox = true;
      else if (key === "checked") checked = true;
    }
    if (!isCheckbox) return null;
    return ` type="checkbox" disabled${checked ? " checked" : ""}`;
  }
  const out = [];
  for (const [, name, ...values] of raw.matchAll(ATTR)) {
    const key = name.toLowerCase();
    const value = unescape(values.find((v) => v !== undefined) ?? "");
    if (key === "href" && tag === "a" && SAFE_URL.test(value)) {
      out.push(`href="${escape(value)}"`);
    } else if (key === "src" && tag === "img" && SAFE_URL.test(value)) {
      out.push(`data-src="${escape(value)}"`);
    } else if (key === "id") {
      const norm = value.replace(/^user-content-/, "");
      if (GITHUB_SAFE_ID.test(norm)) out.push(`id="${escape(norm)}"`);
    } else if (key === "class") {
      const classes = value.split(/\s+/).filter((c) => GITHUB_SAFE_CLASS.test(c));
      if (classes.length) out.push(`class="${escape(classes.join(" "))}"`);
    } else if (key === "lang" && tag === "pre" && GITHUB_SAFE_LANG.test(value)) {
      out.push(`lang="${escape(value.toLowerCase())}"`);
    } else if (ALLOWED_ATTRS[key]?.(value)) {
      out.push(`${key}="${escape(value)}"`);
    }
  }
  return out.length ? " " + out.join(" ") : "";
}

/**
 * Sanitizes HTML returned by GitHub's `POST /markdown` API.
 * Strips script/svg/iframe blocks, keeps only allowlisted tags/classes/attrs, rewrites `img[src]`
 * to `data-src` for capy's image loader, and normalizes mermaid/code blocks for capy's viewer.
 */
export function sanitizeGithubHtml(rawHtml) {
  const stripped = String(rawHtml ?? "").replace(GITHUB_STRIP_BLOCK, "");
  let out = "";
  let last = 0;
  for (const match of stripped.matchAll(TAG)) {
    const [whole, closing, rawName = "", attrs = ""] = match;
    out += escapeText(stripped.slice(last, match.index));
    last = match.index + whole.length;
    const tag = rawName.toLowerCase();
    if (whole.startsWith("<!--")) continue;
    if (!ALLOWED_TAGS.has(tag) && !GITHUB_EXTRA_TAGS.has(tag)) {
      out += escape(whole);
      continue;
    }
    if (closing) {
      out += VOID_TAGS.has(tag) ? "" : `</${tag}>`;
      continue;
    }
    const cleanAttrs = githubAllowedAttrs(tag, attrs);
    if (cleanAttrs === null) continue;
    out += `<${tag}${cleanAttrs}>`;
  }
  out += escapeText(stripped.slice(last));

  // Remove empty heading anchor links left behind after stripping GitHub's octicon SVGs.
  out = out.replace(/<a\b[^>]*\bclass="anchor"[^>]*>\s*<\/a>/gi, "");

  // Normalize GitHub mermaid blocks so MarkdownViewer.renderMermaid() handles them interactively.
  out = out.replace(
    /<div class="highlight highlight-source-mermaid[^"]*">\s*<pre>([\s\S]*?)<\/pre>\s*<\/div>/gi,
    (_, inner) => `<div class="mermaid-block"><pre><code class="language-mermaid">${inner.replace(/<[^>]+>/g, "")}</code></pre></div>`,
  );
  out = out.replace(
    /<pre lang="mermaid">\s*<code>([\s\S]*?)<\/code>\s*<\/pre>/gi,
    (_, inner) => `<div class="mermaid-block"><pre><code class="language-mermaid">${inner}</code></pre></div>`,
  );

  // Tag GitHub highlight blocks with `.code-block` + `data-lang` so the Copy toolbar attaches.
  out = out.replace(
    /<div class="highlight highlight-(?:source|text)-([a-z0-9-]+)([^"]*)">/gi,
    (_, lang, rest) => `<div class="code-block highlight highlight-source-${lang}${rest}" data-lang="${lang}">`,
  );

  return out;
}

/** GitHub-style heading slug: lowercase, strip punctuation, collapse whitespace to single hyphens. */
export function slugifyHeading(text) {
  return String(text ?? "")
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s-]/gu, "")
    .replace(/\s+/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-|-$/g, "");
}

/** Extracts `[^id]: text` footnote definitions outside fenced code blocks. */
function extractFootnotes(markdown) {
  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  const defs = new Map();
  const kept = [];
  let fence = null;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const fenceMatch = line.match(/^\s*(`{3,}|~{3,})/);
    if (fenceMatch) {
      const marker = fenceMatch[1][0];
      if (!fence) fence = { marker, len: fenceMatch[1].length };
      else if (fence.marker === marker && fenceMatch[1].length >= fence.len) fence = null;
      kept.push(line);
      continue;
    }
    if (!fence) {
      const defMatch = line.match(/^\[\^([^\s\]]+)\]:\s*(.*)$/);
      if (defMatch) {
        const id = defMatch[1];
        const parts = [defMatch[2]];
        while (i + 1 < lines.length && /^(?: {2,}|\t)/.test(lines[i + 1])) {
          i++;
          parts.push(lines[i].replace(/^(?: {2,4}|\t)/, ""));
        }
        defs.set(id, parts.join("\n").trim());
        continue;
      }
    }
    kept.push(line);
  }
  return { body: kept.join("\n"), defs };
}

/** Replaces `[^id]` references in rendered HTML outside `<code>`/`<pre>` when a definition exists. */
function injectFootnotes(html, defs, renderInline, backLabel) {
  if (!defs.size) return html;
  const order = [];
  const numbers = new Map();
  let codeDepth = 0;
  const parts = html.split(/(<\/?(?:code|pre)\b[^>]*>)/gi);
  const replaced = parts.map((part, i) => {
    if (i % 2 === 1) {
      if (/^<(?:code|pre)\b/i.test(part)) codeDepth++;
      else if (/^<\/(?:code|pre)\b/i.test(part)) codeDepth = Math.max(0, codeDepth - 1);
      return part;
    }
    if (codeDepth > 0) return part;
    return part.replace(/\[\^([^\s\]]+)\]/g, (whole, id) => {
      if (!defs.has(id)) return whole;
      let num = numbers.get(id);
      if (!num) {
        order.push(id);
        num = order.length;
        numbers.set(id, num);
      }
      const slug = escape(slugifyHeading(id) || String(num));
      return `<sup class="fn-ref"><a href="#fn-${slug}" id="fnref-${slug}">[${num}]</a></sup>`;
    });
  }).join("");

  if (!order.length) return replaced;
  const items = order.map((id, idx) => {
    const slug = escape(slugifyHeading(id) || String(idx + 1));
    const content = renderInline(defs.get(id));
    return `<li id="fn-${slug}">${content} <a class="fn-back" href="#fnref-${slug}" aria-label="${escape(backLabel)}">↩</a></li>`;
  }).join("\n");
  return `${replaced}\n<section class="footnotes"><hr><ol>\n${items}\n</ol></section>\n`;
}

export function renderMarkdown(text, { alertLabels = DEFAULT_ALERT_LABELS, backLabel = "Volver" } = {}) {
  const { body, defs } = extractFootnotes(String(text ?? ""));
  const slugCounts = new Map();

  const marked = new Marked({
    gfm: true,
    renderer: {
      html({ text: raw }) {
        return sanitizeHtml(raw);
      },
      heading({ tokens, depth }) {
        const label = this.parser.parseInline(tokens);
        const plain = label.replace(/<[^>]+>/g, "");
        const base = slugifyHeading(plain) || "section";
        const count = slugCounts.get(base) ?? 0;
        slugCounts.set(base, count + 1);
        const id = count === 0 ? base : `${base}-${count}`;
        return `<h${depth} id="${escape(id)}">${label}</h${depth}>\n`;
      },
      code({ text: code, lang }) {
        const cleanLang = (lang ?? "").trim().split(/\s+/)[0].toLowerCase();
        if (cleanLang === "mermaid") {
          return `<div class="mermaid-block"><pre><code class="language-mermaid">${escape(code)}</code></pre></div>\n`;
        }
        const attr = cleanLang ? ` class="language-${escape(cleanLang)}" data-lang="${escape(cleanLang)}"` : "";
        return `<div class="code-block" data-lang="${escape(cleanLang)}"><pre><code${attr}>${escape(code)}</code></pre></div>\n`;
      },
      blockquote({ tokens }) {
        const inner = this.parser.parse(tokens);
        const match = inner.match(ALERT_RE);
        if (!match) return `<blockquote>\n${inner}</blockquote>\n`;
        const kind = match[1].toLowerCase();
        const title = escape(alertLabels[kind] ?? DEFAULT_ALERT_LABELS[kind] ?? kind);
        const rest = inner.replace(ALERT_RE, "<p>").replace(/^<p>\s*<\/p>\s*/, "");
        return `<div class="md-alert md-alert-${kind}" data-alert="${kind}"><p class="md-alert-title">${title}</p>\n${rest}</div>\n`;
      },
      table(token) {
        let header = "";
        for (const cell of token.header) {
          const align = cell.align ? ` align="${cell.align}"` : "";
          header += `<th${align}>${this.parser.parseInline(cell.tokens)}</th>`;
        }
        let rows = "";
        for (const row of token.rows) {
          let cells = "";
          for (const cell of row) {
            const align = cell.align ? ` align="${cell.align}"` : "";
            cells += `<td${align}>${this.parser.parseInline(cell.tokens)}</td>`;
          }
          rows += `<tr>${cells}</tr>\n`;
        }
        return `<div class="table-wrap"><table><thead><tr>${header}</tr></thead><tbody>\n${rows}</tbody></table></div>\n`;
      },
      list(token) {
        const tag = token.ordered ? "ol" : "ul";
        const start = token.ordered && token.start !== 1 ? ` start="${token.start}"` : "";
        const isTask = token.items.some((item) => item.task);
        const cls = isTask ? ' class="task-list"' : "";
        let items = "";
        for (const item of token.items) items += this.listitem(item);
        return `<${tag}${start}${cls}>\n${items}</${tag}>\n`;
      },
      listitem(item) {
        const cls = item.task ? ' class="task-item"' : "";
        let inner = this.parser.parse(item.tokens);
        if (item.task && !inner.includes('type="checkbox"')) {
          inner = `<input type="checkbox" disabled${item.checked ? " checked" : ""}> ${inner}`;
        }
        return `<li${cls}>${inner}</li>\n`;
      },
      link({ href, title, tokens }) {
        const label = this.parser.parseInline(tokens);
        if (!SAFE_URL.test(href)) return label;
        return `<a href="${escape(href)}"${title ? ` title="${escape(title)}"` : ""}>${label}</a>`;
      },
      image({ href, title, text: alt }) {
        if (!SAFE_URL.test(href)) return escape(alt);
        return `<img data-src="${escape(href)}" alt="${escape(alt)}"${title ? ` title="${escape(title)}"` : ""}>`;
      },
    },
  });

  const html = marked.parse(body);
  return injectFootnotes(html, defs, (src) => marked.parseInline(src), backLabel);
}

/** True when the user has a non-empty text selection (so clicking after a drag should not follow a link). */
export function hasSelection(selection) {
  return Boolean(selection && !selection.isCollapsed && String(selection).trim().length > 0);
}

/** Selects all contents inside `container`, scoping Ctrl+A to the current viewer panel. */
export function selectAllContents(container, doc = document, win = window) {
  if (!container) return;
  const sel = win.getSelection?.();
  if (!sel) return;
  const range = doc.createRange();
  range.selectNodeContents(container);
  sel.removeAllRanges();
  sel.addRange(range);
}

/** What lets a diagram load something, or hide that it does. */
const MAY_LOAD = [
  // HTML in a label: only line breaks, and `<<interface>>` of the class diagrams.
  /<[a-z/!?]/i,
  // Attributes: class diagrams also write tags as `List~T~`.
  /\b(src|srcset|href|data|poster|background|style)\s*=/i,
  // Character references, those of Mermaid (`#40;`) and what it turns them into.
  /&(#|\w+;|lt|gt|amp|quot)/i,
  /#\w+;/,
  /ﬂ°|¶ß/,
  /\\(?!n)/,
  // Directives and the `config` of the front matter can carry CSS.
  /%%\{/,
  /^\s*---[^]*\bconfig\b/i,
  // CSS that loads.
  /(url|src|image|image-set|cross-fade)\s*\(|@import/i,
  // Nodes with an image, and actors of a sequence with an icon, given there or in an element of the page.
  /\bimg\b/i,
  /\bicon\b["']?\s*:/i,
  /\b(properties|details)\s+[^\n:]*:/i,
];

/**
 * Whether drawing this diagram could load something. A name can be written in many ways, so every
 * way to hide one (HTML, references, escapes, directives) is refused too, not only the names.
 */
export function mayLoad(diagram) {
  const plain = diagram
    .replace(/<br\s*\/?>|<<\w+>>/gi, " ")
    // `fill:#333;` is a color. Nothing follows it that it could complete.
    .replace(/:\s*#[0-9a-f]{3,8};(?=\s|$)/gi, ": ");
  return MAY_LOAD.some((sign) => sign.test(plain));
}

/** The remote images of a document that must not use the network, as links. */
export function linkRemoteImages(root) {
  for (const img of root.querySelectorAll("img[data-src]")) {
    if (!/^https:/i.test(img.dataset.src)) continue;
    const link = document.createElement("a");
    link.href = img.dataset.src;
    link.textContent = img.alt || img.dataset.src;
    // An image inside a link already leads somewhere.
    img.replaceWith(img.closest("a") ? link.textContent : link);
  }
}

/** Strict, theme-synced Mermaid configuration derived from capy's CSS tokens. */
export function mermaidConfig(tokens, isLight) {
  const { bg, raised, fg, muted, border, accent, font } = tokens;
  return {
    startOnLoad: false,
    securityLevel: "strict",
    theme: "base",
    darkMode: !isLight,
    themeVariables: {
      darkMode: !isLight,
      background: bg,
      primaryColor: raised,
      primaryTextColor: fg,
      primaryBorderColor: border,
      secondaryColor: bg,
      secondaryTextColor: fg,
      secondaryBorderColor: border,
      tertiaryColor: raised,
      tertiaryTextColor: fg,
      lineColor: muted,
      textColor: fg,
      mainBkg: raised,
      nodeBorder: border,
      clusterBkg: bg,
      clusterBorder: border,
      edgeLabelBackground: bg,
      attributeBackgroundColorOdd: bg,
      attributeBackgroundColorEven: raised,
      actorBkg: raised,
      actorBorder: border,
      actorTextColor: fg,
      signalColor: muted,
      signalTextColor: fg,
      accentColor: accent,
      fontFamily: font,
    },
  };
}

/** Parses an SVG viewBox string ("x y width height") into positive dimensions, or null. */
export function parseViewBox(viewBox) {
  if (!viewBox) return null;
  const parts = String(viewBox).trim().split(/[\s,]+/).map(Number);
  if (parts.length !== 4 || parts.some((n) => !Number.isFinite(n))) return null;
  const [, , width, height] = parts;
  return width > 0 && height > 0 ? { width, height } : null;
}

export function clampDiagramZoom(scale) {
  if (!Number.isFinite(scale)) return 1;
  return Math.min(MAX_DIAGRAM_ZOOM, Math.max(MIN_DIAGRAM_ZOOM, Math.round(scale * 100) / 100));
}

export function stepDiagramZoom(current, delta) {
  return clampDiagramZoom(current * (delta > 0 ? 1.25 : 1 / 1.25));
}

export function fitDiagramZoom(naturalWidth, viewportWidth) {
  if (!naturalWidth || !viewportWidth) return 1;
  return clampDiagramZoom(Math.min(1, viewportWidth / naturalWidth));
}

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
