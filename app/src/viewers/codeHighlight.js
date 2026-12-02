// On-demand syntax highlighting for Markdown code blocks using the bundled CodeMirror/Lezer
// grammars and the active VS Code theme's tokenColors.
import { LanguageDescription } from "@codemirror/language";
import { highlightTree, tagHighlighter } from "@lezer/highlight";
import { highlightSpecs } from "@/editor/highlight.js";

export const MAX_HIGHLIGHT_CHARS = 50_000;
const MAX_LANG_CACHE = 32;

const LANG_ALIASES = {
  sh: "shell", bash: "shell", zsh: "shell", shellscript: "shell",
  yml: "yaml", ts: "typescript", js: "javascript", rs: "rust", py: "python",
  md: "markdown", rb: "ruby", cs: "csharp", cpp: "c++", cxx: "c++", hpp: "c++",
};

const parserCache = new Map();
let languagesPromise = null;

const escapeHtml = (s) => s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

/** Converts a highlightSpecs entry into a safe inline CSS declaration list. */
export function styleForSpec(spec) {
  if (!spec) return "";
  const parts = [];
  if (spec.color) parts.push(`color:${spec.color}`);
  if (spec.fontStyle) parts.push(`font-style:${spec.fontStyle}`);
  if (spec.fontWeight) parts.push(`font-weight:${spec.fontWeight}`);
  if (spec.textDecoration) parts.push(`text-decoration:${spec.textDecoration}`);
  return parts.join(";");
}

async function loadParser(rawLang) {
  const key = LANG_ALIASES[rawLang] ?? rawLang;
  if (parserCache.has(key)) return parserCache.get(key);
  if (!languagesPromise) languagesPromise = import("@codemirror/language-data").then((m) => m.languages);
  const languages = await languagesPromise;
  const desc = LanguageDescription.matchLanguageName(languages, key, true);
  let parser = null;
  if (desc) {
    try {
      const support = await desc.load();
      parser = support?.language?.parser ?? null;
    } catch {
      parser = null;
    }
  }
  if (parserCache.size >= MAX_LANG_CACHE) parserCache.delete(parserCache.keys().next().value);
  parserCache.set(key, parser);
  return parser;
}

/** Highlights `code` for `lang` with the active theme's `tokenColors`, or returns null if unsupported. */
export async function highlightCode(code, lang, tokenColors = null) {
  const cleanLang = (lang ?? "").trim().toLowerCase();
  if (!code || !cleanLang || code.length > MAX_HIGHLIGHT_CHARS) return null;
  const parser = await loadParser(cleanLang);
  if (!parser) return null;

  const specs = highlightSpecs(tokenColors);
  const styles = new Map();
  const rules = specs.map((spec, i) => {
    const cls = `h${i}`;
    styles.set(cls, styleForSpec(spec));
    return { tag: spec.tag, class: cls };
  });
  const highlighter = tagHighlighter(rules);

  const tree = parser.parse(code);
  let out = "";
  let pos = 0;
  highlightTree(tree, highlighter, (from, to, cls) => {
    if (from > pos) out += escapeHtml(code.slice(pos, from));
    const style = cls.split(" ").map((c) => styles.get(c)).filter(Boolean).join(";");
    const text = escapeHtml(code.slice(from, to));
    out += style ? `<span style="${style}">${text}</span>` : text;
    pos = to;
  });
  if (pos < code.length) out += escapeHtml(code.slice(pos));
  return out;
}
