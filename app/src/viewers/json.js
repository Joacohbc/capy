// JSON viewer: parse with a located error, flatten the visible part of the tree into capped rows.

import { extensionOf } from "@/viewers/kinds.js";

export const MAX_JSON_ROWS = 5000;
/** A `.json` this big, or minified on one line, opens in the viewer instead of the editor. */
export const JSON_VIEWER_BYTES = 200 * 1024;
const ONE_LINE_MIN = 500;

/** `{ value }`, or `{ error: { message, line, col } }` with the 1-based position of the first bad character. */
export function parseJson(text) {
  try {
    return { value: JSON.parse(text) };
  } catch (e) {
    const offset = errorOffset(text);
    return { error: { message: String(e?.message ?? e), ...(offset === null ? {} : lineCol(text, offset)) } };
  }
}

export function lineCol(text, offset) {
  const before = text.slice(0, offset);
  const line = before.split("\n").length;
  return { line, col: offset - before.lastIndexOf("\n") };
}

/**
 * Where JSON.parse gave up. WebKit's message carries no position, so a small validator walks the text and
 * returns the offset of the first character that cannot continue a JSON document.
 */
export function errorOffset(text) {
  let i = 0;
  const ws = () => { while (i < text.length && " \t\n\r".includes(text[i])) i++; };
  const fail = () => { throw i; };
  const literal = (word) => { if (text.startsWith(word, i)) i += word.length; else fail(); };
  const string = () => {
    i++;
    while (i < text.length && text[i] !== '"') {
      if (text[i] === "\\") {
        i++;
        if (text[i] === "u") { if (!/^[0-9a-fA-F]{4}$/.test(text.slice(i + 1, i + 5))) fail(); i += 4; }
        else if (!'"\\/bfnrt'.includes(text[i] ?? "")) fail();
      } else if (text.charCodeAt(i) < 0x20) fail();
      i++;
    }
    if (i >= text.length) fail();
    i++;
  };
  const number = () => {
    const m = /^-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?/.exec(text.slice(i));
    if (!m) fail();
    i += m[0].length;
  };
  const value = () => {
    ws();
    const c = text[i];
    if (c === "{") {
      i++; ws();
      if (text[i] === "}") { i++; return; }
      for (;;) {
        ws(); if (text[i] !== '"') fail(); string(); ws();
        if (text[i] !== ":") fail(); i++;
        value(); ws();
        if (text[i] === ",") { i++; continue; }
        if (text[i] === "}") { i++; return; }
        fail();
      }
    }
    if (c === "[") {
      i++; ws();
      if (text[i] === "]") { i++; return; }
      for (;;) {
        value(); ws();
        if (text[i] === ",") { i++; continue; }
        if (text[i] === "]") { i++; return; }
        fail();
      }
    }
    if (c === '"') return string();
    if (c === "t") return literal("true");
    if (c === "f") return literal("false");
    if (c === "n") return literal("null");
    return number();
  };
  try {
    value(); ws();
    return i < text.length ? i : text.length;
  } catch (at) {
    // A RangeError from a very deep document is not a position: no line and column then.
    return typeof at === "number" ? Math.min(at, text.length) : null;
  }
}

const kindOf = (v) => (v === null ? "null" : Array.isArray(v) ? "array" : typeof v);

/** Path of a child as a stable string id: `$`, `$.a`, `$.a[3]`. */
const childPath = (path, key, isArray) => (isArray ? `${path}[${key}]` : `${path}.${JSON.stringify(key)}`);

/**
 * Rows for the open part of the tree, depth first, at most `max`: `{ path, depth, key, kind, value?, size?, open }`.
 * Containers carry `size` (keys or items) and only show children when their path is in `expanded`.
 */
export function flatten(root, expanded, max = MAX_JSON_ROWS) {
  const rows = [];
  let truncated = false;
  const walk = (value, path, key, depth) => {
    if (rows.length >= max) { truncated = true; return; }
    const kind = kindOf(value);
    if (kind !== "object" && kind !== "array") {
      rows.push({ path, depth, key, kind, value });
      return;
    }
    const entries = kind === "array" ? value.map((v, i) => [i, v]) : Object.entries(value);
    const open = expanded.has(path);
    rows.push({ path, depth, key, kind, size: entries.length, open });
    if (!open) return;
    for (const [k, v] of entries) {
      walk(v, childPath(path, k, kind === "array"), k, depth + 1);
      if (truncated) return;
    }
  };
  walk(root, "$", null, 0);
  return { rows, truncated };
}

/** Root and its first level open: the shape is visible without unfolding a large document. */
export const initialExpanded = () => new Set(["$"]);

/**
 * Container paths down to `depth`, in display order and at most `max` (no more rows than that can show), to
 * "expand all" without walking a huge document to the end.
 */
export function expandedTo(root, depth, max = MAX_JSON_ROWS) {
  const out = new Set();
  const walk = (value, path, d) => {
    const kind = kindOf(value);
    if ((kind !== "object" && kind !== "array") || d > depth || out.size >= max) return;
    out.add(path);
    const entries = kind === "array" ? value.map((v, i) => [i, v]) : Object.entries(value);
    for (const [k, v] of entries) {
      if (out.size >= max) return;
      walk(v, childPath(path, k, kind === "array"), d + 1);
    }
  };
  walk(root, "$", 0);
  return out;
}

export const formatJson = (value) => JSON.stringify(value, null, 2);

/** One-line text of a scalar, as JSON writes it. */
export const scalarText = (row) => (row.kind === "string" ? JSON.stringify(row.value) : String(row.value));

/** Whether a `.json` file should skip the editor: large, or minified on a single long line. */
export function prefersJsonViewer(path, text, size = text.length) {
  if (extensionOf(path) !== "json") return false;
  if (size > JSON_VIEWER_BYTES) return true;
  const trimmed = text.trim();
  return trimmed.length > ONE_LINE_MIN && !trimmed.includes("\n");
}
