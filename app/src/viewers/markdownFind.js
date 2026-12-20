// In-document search and DOM highlighting for MarkdownViewer.
// Pure string matching + bounded <mark data-md-find="1"> wrapping so user-authored <mark> tags,
// code copy toolbars, and Mermaid SVGs stay untouched.

export const MAX_FIND_MATCHES = 1000;
export const MAX_PREFILL_CHARS = 200;
export const FIND_DEBOUNCE_MS = 350;

const SKIP_TAGS = new Set(["SVG", "SCRIPT", "STYLE"]);
const SKIP_CLASSES = ["code-toolbar", "mmd-toolbar", "mermaid-block", "md-table-toolbar", "md-expand-btn", "col-resize"];
const BLOCK_TAGS = new Set([
  "ADDRESS", "ARTICLE", "ASIDE", "BLOCKQUOTE", "DD", "DETAILS", "DIV", "DL", "DT",
  "FIGCAPTION", "FIGURE", "FOOTER", "H1", "H2", "H3", "H4", "H5", "H6", "HEADER",
  "HR", "LI", "MAIN", "NAV", "OL", "P", "PRE", "SECTION", "SUMMARY", "TABLE",
  "TBODY", "TD", "TFOOT", "TH", "THEAD", "TR", "UL",
]);

/** Finds non-overlapping literal occurrences of `query` in `text`, capped at `maxMatches`. */
export function findTextRanges(text, query, { caseSensitive = false, maxMatches = MAX_FIND_MATCHES } = {}) {
  if (!text || !query) return { matches: [], truncated: false };
  const haystack = caseSensitive ? text : text.toLowerCase();
  const needle = caseSensitive ? query : query.toLowerCase();
  const step = needle.length;
  const matches = [];
  let truncated = false;
  let pos = 0;

  while (pos <= haystack.length - step) {
    const idx = haystack.indexOf(needle, pos);
    if (idx === -1) break;
    if (matches.length >= maxMatches) {
      truncated = true;
      break;
    }
    matches.push({ start: idx, end: idx + step });
    pos = idx + step;
  }
  return { matches, truncated };
}

/** Circularly steps the active match index; returns -1 when there are no matches. */
export function stepMatchIndex(current, total, delta) {
  if (total <= 0) return -1;
  if (current < 0) return delta >= 0 ? 0 : total - 1;
  return (current + delta % total + total) % total;
}

/** Extracts a trimmed single-line query from a non-collapsed selection inside `container`. */
export function extractSelectionQuery(selection, container) {
  if (!selection || selection.isCollapsed || !container) return "";
  const anchor = selection.anchorNode;
  if (!anchor || !container.contains(anchor)) return "";
  const firstLine = String(selection).split(/\r?\n/)[0].trim();
  return firstLine.slice(0, MAX_PREFILL_CHARS);
}

function shouldSkipElement(el) {
  if (SKIP_TAGS.has(el.tagName)) return true;
  if (!el.classList) return false;
  for (const cls of SKIP_CLASSES) {
    if (el.classList.contains(cls)) return true;
  }
  return false;
}

/** Collects searchable text nodes inside `container`, inserting `\0` between distinct blocks. */
export function collectTextSegments(container) {
  if (!container) return { text: "", segments: [] };
  const segments = [];
  const parts = [];
  let offset = 0;
  let prevBlock = null;

  function walk(node, currentBlock) {
    for (let child = node.firstChild; child; child = child.nextSibling) {
      if (child.nodeType === 1 /* Node.ELEMENT_NODE */) {
        if (shouldSkipElement(child)) continue;
        walk(child, BLOCK_TAGS.has(child.tagName) ? child : currentBlock);
        continue;
      }
      if (child.nodeType !== 3 /* Node.TEXT_NODE */ || !child.data) continue;
      if (prevBlock && currentBlock !== prevBlock) {
        parts.push("\0");
        offset += 1;
      }
      prevBlock = currentBlock;
      const start = offset;
      const end = offset + child.data.length;
      segments.push({ node: child, start, end });
      parts.push(child.data);
      offset = end;
    }
  }

  walk(container, container);
  return { text: parts.join(""), segments };
}

/** Removes all injected search highlights while preserving user-authored `<mark>` elements. */
export function clearHighlights(container) {
  if (!container) return;
  const marks = container.querySelectorAll("mark[data-md-find]");
  const parents = new Set();
  for (const mark of marks) {
    const parent = mark.parentNode;
    if (!parent) continue;
    while (mark.firstChild) parent.insertBefore(mark.firstChild, mark);
    parent.removeChild(mark);
    parents.add(parent);
  }
  for (const parent of parents) parent.normalize();
}

/** Highlights all literal matches of `query` in `container` and returns grouped `<mark>` elements. */
export function applyHighlights(container, query, { caseSensitive = false, maxMatches = MAX_FIND_MATCHES } = {}) {
  clearHighlights(container);
  if (!container || !query) return { total: 0, truncated: false, groups: [] };

  const { text, segments } = collectTextSegments(container);
  const { matches, truncated } = findTextRanges(text, query, { caseSensitive, maxMatches });
  if (!matches.length) return { total: 0, truncated, groups: [] };

  const pieces = [];
  let segIdx = 0;
  for (let matchIndex = 0; matchIndex < matches.length; matchIndex++) {
    const { start, end } = matches[matchIndex];
    while (segIdx < segments.length && segments[segIdx].end <= start) segIdx++;
    for (let s = segIdx; s < segments.length && segments[s].start < end; s++) {
      const seg = segments[s];
      const sliceStart = Math.max(start, seg.start) - seg.start;
      const sliceEnd = Math.min(end, seg.end) - seg.start;
      if (sliceEnd > sliceStart) pieces.push({ node: seg.node, start: sliceStart, end: sliceEnd, matchIndex });
    }
  }

  const doc = container.ownerDocument;
  const groups = Array.from({ length: matches.length }, () => []);
  for (let i = pieces.length - 1; i >= 0; i--) {
    const { node, start, end, matchIndex } = pieces[i];
    if (end < node.data.length) node.splitText(end);
    const target = start > 0 ? node.splitText(start) : node;
    const mark = doc.createElement("mark");
    mark.className = "md-find-hit";
    mark.dataset.mdFind = "1";
    target.parentNode.insertBefore(mark, target);
    mark.appendChild(target);
    groups[matchIndex].unshift(mark);
  }

  return { total: matches.length, truncated, groups };
}

/** Marks the active match, opens any closed ancestor `<details>`, and optionally scrolls it into view. */
export function activateMatch(groups, prevIndex, nextIndex, { scroll = true } = {}) {
  if (prevIndex >= 0 && groups[prevIndex]) {
    for (const mark of groups[prevIndex]) mark.classList.remove("md-find-current");
  }
  const current = nextIndex >= 0 ? groups[nextIndex] : null;
  if (!current?.length) return;
  for (const mark of current) mark.classList.add("md-find-current");

  let el = current[0].parentElement;
  while (el) {
    if (el.tagName === "DETAILS" && !el.open) el.open = true;
    el = el.parentElement;
  }
  if (scroll) current[0].scrollIntoView?.({ block: "center", inline: "nearest" });
}
