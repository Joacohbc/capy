import { runWidth } from "@/terminal/frame.js";

const URL_PATTERN = /\bhttps?:\/\/[^\s<>"'`]+/g;
const TRAILING_PUNCTUATION = /[.,;:!?'"]+$/;
const CLOSERS = { ")": "(", "]": "[", "}": "{" };

const count = (text, ch) => text.split(ch).length - 1;

/** Drops sentence punctuation and closing brackets that the URL itself never opened. */
function trimUrl(url) {
  let out = url;
  for (;;) {
    const next = out.replace(TRAILING_PUNCTUATION, "");
    const last = next.at(-1);
    const opener = CLOSERS[last];
    const trimmed = opener && count(next, last) > count(next, opener) ? next.slice(0, -1) : next;
    if (trimmed === out) return out;
    out = trimmed;
  }
}

/** Plain-text `http(s)` URLs of a row, as half-open cell ranges `[col, end)`. */
export function findUrls(runs) {
  const text = (runs ?? []).map((r) => r.text).join("");
  // Cell of every UTF-16 offset, so regex indices map back to grid columns even past wide chars.
  const cellAt = new Array(text.length + 1);
  let offset = 0;
  let cell = 0;
  for (const ch of text) {
    for (let i = 0; i < ch.length; i++) cellAt[offset + i] = cell;
    offset += ch.length;
    cell += runWidth(ch);
  }
  cellAt[text.length] = cell;
  const found = [];
  for (const match of text.matchAll(URL_PATTERN)) {
    const uri = trimUrl(match[0]);
    if (uri.length <= "https://".length) continue;
    found.push({ col: cellAt[match.index], end: cellAt[match.index + uri.length], uri });
  }
  return found;
}

/** The link under `col`: an OSC 8 hyperlink of the row wins over a URL found in its text. */
export function linkAt(runs, links, col) {
  const inside = (l) => col >= l.col && col < l.end;
  return (links ?? []).find(inside) ?? findUrls(runs).find(inside) ?? null;
}

// A file link naming another machine (`ls --hyperlink` over a manual ssh) must not open the
// local file that happens to share its path.
const LOCAL_FILE_HOSTS = ["", "localhost"];

/**
 * What opening `uri` means: a web page for the browser or a file for capy's editor. Anything else
 * (custom schemes, `javascript:`, malformed text, files on other hosts) is not openable.
 */
export function linkTarget(uri) {
  let url;
  try {
    url = new URL(uri);
  } catch {
    return null;
  }
  if (url.protocol === "https:" || url.protocol === "http:") return { kind: "web", url: url.href };
  if (url.protocol !== "file:" || !LOCAL_FILE_HOSTS.includes(url.hostname)) return null;
  let path;
  try {
    path = decodeURIComponent(url.pathname);
  } catch {
    return null;
  }
  return path.startsWith("/") && path.length > 1 ? { kind: "file", path } : null;
}
