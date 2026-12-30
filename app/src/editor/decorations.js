// Editor decorations computed from the document: git change markers against the index, bracket
// pair colors and indent colors. Pure helpers come first (unit-tested); the CodeMirror
// extensions below only feed them the visible ranges.
import { RangeSetBuilder, StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, ViewPlugin, gutter } from "@codemirror/view";
import { StreamLanguage, language, syntaxTree } from "@codemirror/language";
import { Chunk } from "@codemirror/merge";

/** Bracket and indent colors cycle through this many tokens (`--bracket-1..N`). */
export const PALETTE_SIZE = 3;
/** Beyond this size the plain-text bracket scan (no syntax tree) is skipped. */
export const SCAN_LIMIT = 100_000;
const DIFF_CONFIG = { scanLimit: 5000, timeout: 200 };
const OPENERS = { "(": ")", "[": "]", "{": "}" };
const CLOSERS = { ")": "(", "]": "[", "}": "{" };

/** 1-based `[first, last]` lines a chunk side covers (`last < first` when it covers none). */
function chunkLines(doc, from, to) {
  if (doc.length === 0) return [1, 0];
  if (from === to) {
    const first = from > doc.length ? doc.lines + 1 : doc.lineAt(from).number;
    return [first, first - 1];
  }
  return [doc.lineAt(from).number, doc.lineAt(Math.min(to - 1, doc.length)).number];
}

/** Beyond this many line pairs a chunk is classified as a whole instead of diffed line by line. */
const LINE_DIFF_LIMIT = 250_000;

/** Pairs of equal lines (`[i, j]`, 0-based) in a longest common subsequence of `a` and `b`. */
function commonLines(a, b) {
  const n = a.length;
  const m = b.length;
  const len = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) len[i][j] = a[i] === b[j] ? len[i + 1][j + 1] + 1 : Math.max(len[i + 1][j], len[i][j + 1]);
  }
  const pairs = [];
  for (let i = 0, j = 0; i < n && j < m;) {
    if (a[i] === b[j]) pairs.push([i++, j++]);
    else if (len[i + 1][j] >= len[i][j + 1]) i++;
    else j++;
  }
  return pairs;
}

function pushGap(out, removed, b1, b2, docLines) {
  if (b1 > b2) {
    if (removed) out.push(b1 > docLines ? { line: docLines, kind: "deletedBelow" } : { line: b1, kind: "deleted" });
    return;
  }
  const kind = removed ? "modified" : "added";
  for (let line = b1; line <= b2; line++) out.push({ line, kind });
}

/**
 * Line markers for the chunks between the base (index) text and the buffer:
 * `{ line, kind }` with kind `added` | `modified` | `deleted` (lines removed above `line`) |
 * `deletedBelow` (lines removed after the last line). Each chunk is diffed again line by line,
 * so lines kept inside a chunk (a blank line between two removals) are not reported as modified.
 */
export function changeMarkers(chunks, base, doc) {
  const out = [];
  for (const chunk of chunks) {
    const [a1, a2] = chunkLines(base, chunk.fromA, chunk.toA);
    const [b1, b2] = chunkLines(doc, chunk.fromB, chunk.toB);
    const aCount = a2 - a1 + 1;
    const bCount = b2 - b1 + 1;
    if (aCount <= 0 || bCount <= 0 || aCount * bCount > LINE_DIFF_LIMIT) {
      pushGap(out, aCount > 0, b1, b2, doc.lines);
      continue;
    }
    const a = Array.from({ length: aCount }, (_, i) => base.line(a1 + i).text);
    const b = Array.from({ length: bCount }, (_, i) => doc.line(b1 + i).text);
    let i = 0;
    let j = 0;
    for (const [mi, mj] of [...commonLines(a, b), [aCount, bCount]]) {
      if (mi > i || mj > j) pushGap(out, mi > i, b1 + j, b1 + mj - 1, doc.lines);
      i = mi + 1;
      j = mj + 1;
    }
  }
  return out;
}

/**
 * Indent width the document uses: the most frequent step (2–8 columns) between consecutive
 * space-indented lines among the first `sample` lines, or `tabSize` when there is none (tabs).
 */
export function detectIndentWidth(doc, tabSize, sample = 1000) {
  const counts = new Map();
  let prev = null;
  for (let n = 1; n <= Math.min(doc.lines, sample); n++) {
    const text = doc.line(n).text;
    const indent = text.length - text.trimStart().length;
    if (indent === text.length) continue;
    if (text.slice(0, indent).includes("\t")) {
      prev = null;
      continue;
    }
    const step = prev === null ? 0 : Math.abs(indent - prev);
    if (step >= 2 && step <= 8) counts.set(step, (counts.get(step) ?? 0) + 1);
    prev = indent;
  }
  let best = tabSize;
  let bestCount = 0;
  for (const [step, count] of counts) {
    if (count > bestCount || (count === bestCount && step < best)) [best, bestCount] = [step, count];
  }
  return best;
}

/**
 * `{ from, to, level }` offsets (relative to the line) of each full `unit`-column indent level in
 * `text`'s leading whitespace; tabs advance to the next `tabSize` stop.
 */
export function indentSegments(text, unit, tabSize = unit) {
  const out = [];
  let col = 0;
  let unitStart = 0;
  let i = 0;
  for (; i < text.length && (text[i] === " " || text[i] === "\t"); i++) {
    col = text[i] === "\t" ? (Math.floor(col / tabSize) + 1) * tabSize : col + 1;
    if (col % unit === 0) {
      out.push({ from: unitStart, to: i + 1, level: col / unit - 1 });
      unitStart = i + 1;
    }
  }
  return i === text.length ? [] : out;
}

/**
 * Depth of every bracket in `text` whose offset falls in `[from, to)`, scanning from the start.
 * `skip(pos)` excludes brackets inside strings or comments. Unmatched closers get depth -1.
 */
export function scanBrackets(text, from, to, skip = () => false) {
  const out = [];
  const stack = [];
  for (let pos = 0; pos < to && pos < text.length; pos++) {
    const ch = text[pos];
    const isOpen = ch in OPENERS;
    if (!isOpen && !(ch in CLOSERS)) continue;
    if (skip(pos)) continue;
    let depth;
    if (isOpen) {
      depth = stack.length;
      stack.push(ch);
    } else if (stack[stack.length - 1] === CLOSERS[ch]) {
      stack.pop();
      depth = stack.length;
    } else {
      depth = -1;
    }
    if (pos >= from) out.push({ pos, depth });
  }
  return out;
}

const isBracketNode = (node) => node.to - node.from === 1 && (node.name in OPENERS || node.name in CLOSERS);

/**
 * Brackets still open at `pos`: for each ancestor of `pos`, the unclosed bracket tokens among its
 * children before `pos`. One pass over each ancestor's children, not one per bracket.
 */
export function depthAt(tree, pos) {
  let depth = 0;
  for (let n = tree.resolveInner(pos, 1); n; n = n.parent) {
    let open = 0;
    for (let child = n.firstChild; child && child.from < pos; child = child.nextSibling) {
      if (child.to > pos || !isBracketNode(child)) continue;
      if (child.name in OPENERS) open++;
      else if (open > 0) open--;
    }
    depth += open;
  }
  return depth;
}

/** Bracket tokens in `[from, to)` with their depth, walking the syntax tree forward from `from`. */
export function treeBrackets(tree, from, to) {
  const out = [];
  let depth = depthAt(tree, from);
  tree.iterate({ from, to, enter: (ref) => {
    if (!isBracketNode(ref) || ref.from < from) return;
    if (ref.name in OPENERS) out.push({ pos: ref.from, depth: depth++ });
    else out.push({ pos: ref.from, depth: depth > 0 ? --depth : -1 });
  } });
  return out;
}

const usesTree = (state) => {
  const lang = state.facet(language);
  return Boolean(lang) && !(lang instanceof StreamLanguage);
};

/** Brackets in each of `ranges` with their depth, from the Lezer tree or, for stream languages and plain text, one text scan. */
export function bracketsIn(state, ranges) {
  if (!ranges.length) return [];
  const tree = syntaxTree(state);
  if (usesTree(state)) return ranges.flatMap(({ from, to }) => treeBrackets(tree, from, to));
  if (state.doc.length > SCAN_LIMIT) return [];
  const end = ranges[ranges.length - 1].to;
  const skip = (pos) => /string|comment/.test(tree.resolveInner(pos, 1).name);
  const found = scanBrackets(state.doc.sliceString(0, end), ranges[0].from, end, skip);
  return found.filter(({ pos }) => ranges.some((r) => pos >= r.from && pos < r.to));
}

// ── Git change gutter ────────────────────────────────────────────────────────────────────

/** Replaces the base text (index contents) the buffer is compared against; `null` clears markers. */
const MAX_SHOWN_LINES = 5000;
const shownLine = Decoration.line({ class: "cm-shownLine" });

/** Highlights the lines `{ from, to }` (1-based) an agent points at, until the user clicks or edits. */
export const showLines = StateEffect.define();

export const shownLines = StateField.define({
  create: () => Decoration.none,
  update(shown, tr) {
    for (const effect of tr.effects) {
      if (!effect.is(showLines)) continue;
      const { doc } = tr.state;
      const first = Math.min(effect.value.from, doc.lines);
      const last = Math.min(effect.value.to, doc.lines, first + MAX_SHOWN_LINES);
      return Decoration.set(Array.from({ length: last - first + 1 }, (_, i) => shownLine.range(doc.line(first + i).from)));
    }
    if (tr.isUserEvent("select") || tr.isUserEvent("input") || tr.isUserEvent("delete")) return Decoration.none;
    return shown.map(tr.changes);
  },
  provide: (field) => EditorView.decorations.from(field),
});

export const setGitBase = StateEffect.define();

const changesField = StateField.define({
  create: () => ({ base: null, chunks: [] }),
  update(value, tr) {
    for (const effect of tr.effects) {
      if (!effect.is(setGitBase)) continue;
      const base = effect.value == null ? null : tr.state.toText(effect.value);
      return { base, chunks: base ? Chunk.build(base, tr.state.doc, DIFF_CONFIG) : [] };
    }
    if (!value.base || !tr.docChanged) return value;
    return { base: value.base, chunks: Chunk.updateB(value.chunks, value.base, tr.state.doc, tr.changes, DIFF_CONFIG) };
  },
});

class ChangeMarker extends GutterMarker {
  constructor(kind) {
    super();
    this.elementClass = `cm-git-${kind}`;
  }
}
const MARKERS = Object.fromEntries(["added", "modified", "deleted", "deletedBelow"].map((k) => [k, new ChangeMarker(k)]));

const markerSets = new WeakMap();

/** Gutter markers for the current field value, built once per value (the gutter asks on every update). */
function markerSet(state) {
  const field = state.field(changesField);
  let set = markerSets.get(field);
  if (!set) markerSets.set(field, (set = buildMarkerSet(field, state.doc)));
  return set;
}

function buildMarkerSet(field, doc) {
  const builder = new RangeSetBuilder();
  const markers = changeMarkers(field.chunks, field.base, doc).sort((a, b) => a.line - b.line);
  for (const { line, kind } of markers) {
    const pos = doc.line(line).from;
    builder.add(pos, pos, MARKERS[kind]);
  }
  return builder.finish();
}

const changeGutter = [
  changesField,
  gutter({
    class: "cm-git-gutter",
    markers: (view) => markerSet(view.state),
    lineMarkerChange: (update) => update.startState.field(changesField) !== update.state.field(changesField),
  }),
];

/** The field always stays installed so the base survives toggling the gutter. */
export const gitChanges = (enabled) => (enabled ? changeGutter : changesField);

/** True when the current base equals `text`, so a refresh with the same index contents is a no-op. */
export function sameGitBase(state, text) {
  const base = state.field(changesField, false)?.base ?? null;
  return text == null ? base == null : base != null && base.length === text.length && base.toString() === text;
}

// ── Bracket and indent colors ─────────────────────────────────────────────────────────────

const bracketMarks = Array.from({ length: PALETTE_SIZE }, (_, i) => Decoration.mark({ class: `cm-bracket-${i + 1}` }));
const unmatchedMark = Decoration.mark({ class: "cm-bracket-unmatched" });
const indentMarks = Array.from({ length: PALETTE_SIZE }, (_, i) => Decoration.mark({ class: `cm-indent-${i + 1}` }));

function bracketDecorations(view) {
  const builder = new RangeSetBuilder();
  for (const { pos, depth } of bracketsIn(view.state, view.visibleRanges)) {
    builder.add(pos, pos + 1, depth < 0 ? unmatchedMark : bracketMarks[depth % PALETTE_SIZE]);
  }
  return builder.finish();
}

/** Start offsets of the lines touching `ranges`, each once (ranges can split one long line). */
export function linesIn(doc, ranges) {
  const out = [];
  let next = 0;
  for (const { from, to } of ranges) {
    for (let pos = Math.max(from, next); pos <= to && pos <= doc.length;) {
      const line = doc.lineAt(pos);
      out.push(line.from);
      next = pos = line.to + 1;
    }
  }
  return out;
}

function indentDecorations(view, unit) {
  const builder = new RangeSetBuilder();
  const { doc, tabSize } = view.state;
  for (const start of linesIn(doc, view.visibleRanges)) {
    const line = doc.lineAt(start);
    for (const seg of indentSegments(line.text, unit, tabSize)) builder.add(line.from + seg.from, line.from + seg.to, indentMarks[seg.level % PALETTE_SIZE]);
  }
  return builder.finish();
}

const bracketPlugin = ViewPlugin.fromClass(class {
  constructor(view) {
    this.decorations = bracketDecorations(view);
  }
  update(update) {
    if (update.docChanged || update.viewportChanged || syntaxTree(update.startState) !== syntaxTree(update.state)) this.decorations = bracketDecorations(update.view);
  }
}, { decorations: (plugin) => plugin.decorations });

const indentPlugin = ViewPlugin.fromClass(class {
  constructor(view) {
    this.unit = detectIndentWidth(view.state.doc, view.state.tabSize);
    this.decorations = indentDecorations(view, this.unit);
  }
  update(update) {
    const tabChanged = update.startState.tabSize !== update.state.tabSize;
    if (update.docChanged || tabChanged) this.unit = detectIndentWidth(update.state.doc, update.state.tabSize);
    if (update.docChanged || update.viewportChanged || tabChanged) this.decorations = indentDecorations(update.view, this.unit);
  }
}, { decorations: (plugin) => plugin.decorations });

export const bracketColors = () => bracketPlugin;
export const indentColors = () => indentPlugin;
