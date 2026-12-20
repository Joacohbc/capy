// Document model of a .capynote (.docs/notes.md): doc.json v3 and note.md.
// Unknown block fields survive (kept in `extra`) for format v4.
import { normalizeColumnWidths } from "@/viewers/tableWidths.js";

export const MAX_BLOCKS = 80;
export const MAX_IMAGES = 20;
export const MAX_TABLE_ROWS = 25;
export const MAX_TABLE_COLS = 10;
export const MAX_TEXT_CHARS = 200_000;
// Warning thresholds kept equal to crates/capy-note/src/archive.rs (notes.test.js checks both sides).
export const MAX_IMAGE_BYTES = 10 * 1024 * 1024;
export const MAX_AUDIO_BYTES = 20 * 1024 * 1024;
export const MAX_ASSET_BYTES = 50 * 1024 * 1024;
export const MAX_ARCHIVE_BYTES = 250 * 1024 * 1024;
export const MAX_UNCOMPRESSED_BYTES = 300 * 1024 * 1024;
export const MAX_COMPRESSION_RATIO = 100;
export const ALLOWED_IMAGE_EXTS = new Set(["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"]);
// Video and audio chips make a note format v4 (.docs/notes.md); notes without them stay v3.
export const VIDEO_EXTS = new Set(["mp4", "webm", "mov", "m4v", "ogv"]);
export const AUDIO_EXTS = new Set(["mp3", "ogg", "oga", "opus", "wav", "m4a", "flac", "aac"]);
export const ALLOWED_MEDIA_EXTS = new Set([...ALLOWED_IMAGE_EXTS, ...VIDEO_EXTS, ...AUDIO_EXTS]);
export const DOC_JSON_VERSION = 3;
export const MEDIA_DOC_JSON_VERSION = 4;
export const MAX_DOC_JSON_VERSION = MEDIA_DOC_JSON_VERSION;

function versionOf(value) {
  let parsed = value;
  if (typeof parsed === "string") {
    try { parsed = JSON.parse(parsed); } catch { return DOC_JSON_VERSION; }
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return DOC_JSON_VERSION;
  if (!Object.prototype.hasOwnProperty.call(parsed, "version")) return DOC_JSON_VERSION;
  const version = parsed.version;
  if (typeof version === "number" && Number.isInteger(version) && version >= 0) return version;
  return MAX_DOC_JSON_VERSION + 1;
}

/** A note written by a newer editor opens read-only so capy never drops its fields. */
export function isReadOnlyVersion(docJson, meta) {
  return versionOf(docJson) > MAX_DOC_JSON_VERSION || versionOf(meta) > MAX_DOC_JSON_VERSION;
}

/** Parses meta.json received as a raw string; anything that is not a JSON object becomes {}. */
export function parseMetaJson(value) {
  let parsed = value;
  if (typeof parsed === "string") {
    try { parsed = JSON.parse(parsed); } catch { return {}; }
  }
  return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : {};
}

/** "image", "video" or "audio" by file extension. */
export function mediaOf(name) {
  const ext = String(name ?? "").split(".").pop().toLowerCase();
  if (VIDEO_EXTS.has(ext)) return "video";
  if (AUDIO_EXTS.has(ext)) return "audio";
  return "image";
}

export function mediaLimitBytes(name) {
  const ext = String(name ?? "").split(".").pop().toLowerCase();
  if (VIDEO_EXTS.has(ext)) return MAX_ASSET_BYTES;
  if (AUDIO_EXTS.has(ext)) return MAX_AUDIO_BYTES;
  if (ALLOWED_IMAGE_EXTS.has(ext)) return MAX_IMAGE_BYTES;
  return MAX_ASSET_BYTES;
}

const thresholdCrossed = (before, after, limit) => {
  const b = Number(before) || 0;
  const a = Number(after) || 0;
  return b <= limit && a > limit;
};

/** Pure helper: returns each warning threshold an action crosses from `before` to `after`. */
export function thresholdWarnings(before = {}, after = {}) {
  const b = before ?? {};
  const a = after ?? {};
  const warnings = [];
  if (thresholdCrossed(b.attachments, a.attachments, MAX_IMAGES)) {
    warnings.push({ key: "attachments", n: a.attachments, limit: MAX_IMAGES });
  }
  const beforeFiles = new Map((Array.isArray(b.files) ? b.files : b.file ? [b.file] : []).map((f) => [f?.key ?? f?.name ?? "", f]));
  const afterFiles = Array.isArray(a.files) ? a.files : a.file ? [a.file] : [];
  for (const file of afterFiles) {
    const limit = mediaLimitBytes(file?.name || "");
    const beforeBytes = Number(beforeFiles.get(file?.key ?? file?.name ?? "")?.bytes) || 0;
    const afterBytes = Number(file?.bytes) || 0;
    if (thresholdCrossed(beforeBytes, afterBytes, limit)) {
      warnings.push({ key: "fileSize", name: file.name || "", bytes: afterBytes, limit });
    }
  }
  if (thresholdCrossed(b.totalBytes, a.totalBytes, MAX_ARCHIVE_BYTES)) {
    warnings.push({ key: "noteSize", bytes: a.totalBytes, limit: MAX_ARCHIVE_BYTES });
  }
  if (thresholdCrossed(b.blocks, a.blocks, MAX_BLOCKS)) {
    warnings.push({ key: "blocks", n: a.blocks, limit: MAX_BLOCKS });
  }
  if (thresholdCrossed(b.tableRows, a.tableRows, MAX_TABLE_ROWS)) {
    warnings.push({ key: "tableRows", n: a.tableRows, limit: MAX_TABLE_ROWS });
  }
  if (thresholdCrossed(b.tableCols, a.tableCols, MAX_TABLE_COLS)) {
    warnings.push({ key: "tableCols", n: a.tableCols, limit: MAX_TABLE_COLS });
  }
  if (thresholdCrossed(b.chars, a.chars, MAX_TEXT_CHARS)) {
    warnings.push({ key: "chars", n: a.chars, limit: MAX_TEXT_CHARS });
  }
  return warnings;
}

const MEDIA_WORD = { image: "Image", video: "Video", audio: "Audio" };

export const hasMedia = (blocks) => listImageChips(blocks).some((c) => (c.image.media ?? "image") !== "image");
export const CHIP_CHAR = "\uFFFC";

export const EMPTY_MARKS = Object.freeze({
  bold: false,
  italic: false,
  underline: false,
  strike: false,
  code: false,
  link: null,
});

const MARK_KEYS = ["bold", "italic", "underline", "strike", "code", "link"];

const TEXT_BLOCK_TYPES = new Set([
  "paragraph",
  "heading",
  "bullet",
  "numbered",
  "check",
  "quote",
  "codeblock",
]);

let blockSeq = 0;
let nodeSeq = 0;

export function makeBlockId() {
  blockSeq += 1;
  return `b-${Date.now().toString(36)}-${blockSeq.toString(36)}`;
}

export function makeNodeId() {
  nodeSeq += 1;
  return `n-${Date.now().toString(36)}-${nodeSeq.toString(36)}`;
}

const KNOWN_BLOCK_KEYS = new Set(["id", "type", "level", "indent", "checked", "children", "runs", "rows", "extra"]);
const KNOWN_CHIP_KEYS = new Set(["type", "id", "archivePath", "assetName", "caption", "width", "height", "sizeBytes", "media", "files"]);

const isValidTableColWidths = (value) =>
  Array.isArray(value) && value.every((width) => width === null || (typeof width === "number" && Number.isFinite(width) && width > 0));
const isValidCellWrap = (value) => value === "wrap" || value === "truncate";

function isKnownTableField(raw, key, value) {
  if (raw?.type !== "table") return false;
  if (key === "colWidths") return isValidTableColWidths(value);
  if (key === "cellWrap") return isValidCellWrap(value);
  return false;
}

function extraFields(raw) {
  const out = {};
  for (const [key, value] of Object.entries(raw ?? {})) {
    if (KNOWN_BLOCK_KEYS.has(key) || isKnownTableField(raw, key, value)) continue;
    out[key] = value;
  }
  return Object.keys(out).length ? { extra: out } : {};
}

function tableLayoutFields(raw) {
  const out = {};
  if (isValidTableColWidths(raw?.colWidths)) out.colWidths = normalizeColumnWidths(raw.colWidths);
  if (isValidCellWrap(raw?.cellWrap)) out.cellWrap = raw.cellWrap;
  return out;
}

export function chipExtraFields(raw) {
  const out = {};
  for (const [key, value] of Object.entries(raw ?? {})) if (!KNOWN_CHIP_KEYS.has(key)) out[key] = value;
  return Object.keys(out).length ? out : undefined;
}

export function isTextBlock(block) {
  return Boolean(block && TEXT_BLOCK_TYPES.has(block.type));
}

export function isChip(node) {
  return node?.type === "chip";
}

export function makeImageChip(meta, caption = "") {
  const image = {
    assetName: meta.assetName || "image.png",
    stagedName: meta.stagedName,
    relPath: meta.relPath,
    caption: String(caption || meta.caption || ""),
    width: meta.width || 640,
    height: meta.height || 400,
    sizeBytes: meta.sizeBytes || 0,
    media: meta.media || mediaOf(meta.assetName || meta.stagedName),
  };
  if (Array.isArray(meta.files) && meta.files.length) image.files = meta.files.map((file) => ({ ...file }));
  if (meta.extra && Object.keys(meta.extra).length) image.extra = { ...meta.extra };
  return { type: "chip", id: makeNodeId(), text: CHIP_CHAR, image };
}

function cloneChip(node, freshId = false) {
  const image = { ...node.image };
  if (Array.isArray(node.image?.files)) image.files = node.image.files.map((file) => ({ ...file }));
  if (node.image?.extra) image.extra = { ...node.image.extra };
  return { type: "chip", id: freshId || !node.id ? makeNodeId() : node.id, text: CHIP_CHAR, image };
}

export function normalizeMarks(marks) {
  const link = typeof marks?.link === "string" && marks.link.trim() ? marks.link.trim() : null;
  return {
    bold: Boolean(marks?.bold),
    italic: Boolean(marks?.italic),
    underline: Boolean(marks?.underline),
    strike: Boolean(marks?.strike),
    code: Boolean(marks?.code),
    link,
  };
}

export function marksEqual(a, b) {
  return (
    Boolean(a?.bold) === Boolean(b?.bold) &&
    Boolean(a?.italic) === Boolean(b?.italic) &&
    Boolean(a?.underline) === Boolean(b?.underline) &&
    Boolean(a?.strike) === Boolean(b?.strike) &&
    Boolean(a?.code) === Boolean(b?.code) &&
    (a?.link || null) === (b?.link || null)
  );
}

function stripChipChars(text) {
  return String(text ?? "").split(CHIP_CHAR).join("");
}

export function normalizeRuns(runs) {
  const out = [];
  for (const raw of runs ?? []) {
    if (!raw) continue;
    if (isChip(raw)) {
      if (!raw.image?.stagedName) continue;
      out.push(raw);
      continue;
    }
    if (typeof raw.text !== "string") continue;
    const clean = stripChipChars(raw.text);
    if (!clean.length) continue;
    const m = normalizeMarks(raw);
    const prev = out[out.length - 1];
    if (prev && !isChip(prev) && marksEqual(prev, m)) {
      prev.text += clean;
    } else {
      out.push({ type: "text", text: clean, ...m });
    }
  }
  return out;
}

export function runsLength(runs) {
  let len = 0;
  for (const r of runs ?? []) len += isChip(r) ? 1 : (r?.text?.length ?? 0);
  return len;
}

export function runsPlainText(runs) {
  return (runs ?? []).map(r => (isChip(r) ? CHIP_CHAR : r?.text || "")).join("");
}

export function chipLabel(node, ordinal) {
  const cap = node?.image?.caption;
  const word = MEDIA_WORD[node?.image?.media] ?? "Image";
  return cap ? `[${word} #${ordinal}: ${cap}]` : `[${word} #${ordinal}]`;
}

export function runsClipboardText(runs, ordinals) {
  return (runs ?? []).map(r => (isChip(r) ? chipLabel(r, ordinals?.get(r.id) ?? "?") : r?.text || "")).join("");
}

export function getMarksAtOffset(runs, offset) {
  const list = runs ?? [];
  if (!list.length) return { ...EMPTY_MARKS };
  const target = offset > 0 ? offset - 1 : 0;
  let pos = 0;
  let lastText = null;
  for (const r of list) {
    const len = isChip(r) ? 1 : (r.text?.length ?? 0);
    if (target < pos + len) {
      if (!isChip(r)) return normalizeMarks(r);
      return lastText ? normalizeMarks(lastText) : { ...EMPTY_MARKS };
    }
    if (!isChip(r)) lastText = r;
    pos += len;
  }
  return lastText ? normalizeMarks(lastText) : { ...EMPTY_MARKS };
}

export function sliceRuns(runs, start, end) {
  const list = runs ?? [];
  const total = runsLength(list);
  const s = Math.max(0, Math.min(total, start));
  const e = Math.max(s, Math.min(total, end));
  if (s === e) return [];
  const out = [];
  let pos = 0;
  for (const r of list) {
    if (isChip(r)) {
      if (pos >= s && pos < e) out.push(r);
      pos += 1;
      continue;
    }
    const len = r.text?.length ?? 0;
    const rEnd = pos + len;
    if (rEnd > s && pos < e) {
      const a = Math.max(0, s - pos);
      const b = Math.min(len, e - pos);
      if (b > a) out.push({ type: "text", text: r.text.slice(a, b), ...normalizeMarks(r) });
    }
    pos = rEnd;
  }
  return normalizeRuns(out);
}

export function cloneRuns(runs, { freshChipIds = false } = {}) {
  return (runs ?? []).map(r => (isChip(r) ? cloneChip(r, freshChipIds) : { ...r }));
}

export function concatRuns(a, b) {
  return normalizeRuns([...(a ?? []), ...(b ?? [])]);
}

export function splitRunsAtOffset(runs, offset) {
  const total = runsLength(runs);
  const pos = Math.max(0, Math.min(total, offset));
  return {
    before: sliceRuns(runs, 0, pos),
    after: sliceRuns(runs, pos, total),
  };
}

export function insertNodesIntoRuns(runs, start, end, nodes) {
  const total = runsLength(runs);
  const s = Math.max(0, Math.min(total, start));
  const e = Math.max(s, Math.min(total, end));
  const middle = normalizeRuns(nodes ?? []);
  const next = normalizeRuns([...sliceRuns(runs, 0, s), ...middle, ...sliceRuns(runs, e, total)]);
  return { runs: next, caret: Math.min(runsLength(next), s + runsLength(middle)) };
}

export function insertTextIntoRuns(runs, start, end, text, marks = EMPTY_MARKS) {
  const str = stripChipChars(text);
  return insertNodesIntoRuns(runs, start, end, str ? [{ type: "text", text: str, ...normalizeMarks(marks) }] : []);
}

export function deleteRangeFromRuns(runs, start, end) {
  return insertNodesIntoRuns(runs, start, end, []);
}

export function rangeHasMark(runs, start, end, markKey) {
  const texts = sliceRuns(runs, start, end).filter(r => !isChip(r));
  if (!texts.length) return false;
  return texts.every(r => (markKey === "link" ? Boolean(r.link) : Boolean(r[markKey])));
}

export function setMarkOnRange(runs, start, end, markKey, markValue) {
  const total = runsLength(runs);
  const s = Math.max(0, Math.min(total, start));
  const e = Math.max(s, Math.min(total, end));
  if (s === e || !MARK_KEYS.includes(markKey)) return normalizeRuns(runs);
  const mid = sliceRuns(runs, s, e).map(r => (isChip(r) ? r : { ...r, [markKey]: markValue }));
  return normalizeRuns([...sliceRuns(runs, 0, s), ...mid, ...sliceRuns(runs, e, total)]);
}

export function toggleMarkOnRange(runs, start, end, markKey, markValue = true) {
  const allHave = rangeHasMark(runs, start, end, markKey);
  const nextVal = allHave ? (markKey === "link" ? null : false) : markValue;
  return setMarkOnRange(runs, start, end, markKey, nextVal);
}

export function clearFormattingOnRange(runs, start, end) {
  const total = runsLength(runs);
  const s = Math.max(0, Math.min(total, start));
  const e = Math.max(s, Math.min(total, end));
  if (s === e) return normalizeRuns(runs);
  const mid = sliceRuns(runs, s, e).map(r => (isChip(r) ? r : { type: "text", text: r.text, ...EMPTY_MARKS }));
  return normalizeRuns([...sliceRuns(runs, 0, s), ...mid, ...sliceRuns(runs, e, total)]);
}

function splitTokensKeepingWhitespace(str) {
  const out = [];
  const re = /\S+|[ \t]+|\n/g;
  let m;
  while ((m = re.exec(str)) !== null) {
    out.push(m[0]);
  }
  return out;
}

function caretOnlyToken(offset) {
  return {
    text: "",
    marks: { ...EMPTY_MARKS },
    selected: false,
    startOffset: offset,
    endOffset: offset,
    hasCaret: true,
    caretLocalOffset: 0,
    isNewline: false,
    chip: null,
  };
}

export function segmentRunsForRender(runs, selStart = -1, selEnd = -1, caretPos = -1) {
  const list = normalizeRuns(runs);
  const total = runsLength(list);
  const hasSel = selStart >= 0 && selEnd > selStart;

  if (!list.length) {
    return [{ ...caretOnlyToken(0), hasCaret: caretPos === 0 }];
  }

  const tokens = [];
  let pos = 0;

  const pushSlice = (text, marks, sOff, eOff) => {
    if (!text.length) return;
    if (text === "\n") {
      tokens.push({
        text: "",
        marks,
        selected: hasSel && sOff >= selStart && eOff <= selEnd,
        startOffset: sOff,
        endOffset: eOff,
        hasCaret: caretPos === sOff,
        caretLocalOffset: 0,
        isNewline: true,
        chip: null,
      });
      return;
    }
    const isEndCaret = eOff === total && caretPos === total;
    const hasCaret = caretPos >= sOff && (caretPos < eOff || isEndCaret);
    const caretLocalOffset = hasCaret ? Math.max(0, Math.min(text.length, caretPos - sOff)) : -1;
    tokens.push({
      text,
      marks,
      selected: hasSel && sOff < selEnd && eOff > selStart,
      startOffset: sOff,
      endOffset: eOff,
      hasCaret,
      caretLocalOffset,
      isNewline: false,
      chip: null,
    });
  };

  for (const r of list) {
    if (isChip(r)) {
      const isEndCaret = pos + 1 === total && caretPos === total;
      tokens.push({
        text: "",
        marks: { ...EMPTY_MARKS },
        selected: hasSel && pos >= selStart && pos < selEnd,
        startOffset: pos,
        endOffset: pos + 1,
        hasCaret: caretPos === pos || isEndCaret,
        caretLocalOffset: caretPos === pos ? 0 : 1,
        isNewline: false,
        chip: r,
      });
      pos += 1;
      continue;
    }
    const marks = normalizeMarks(r);
    const pieces = splitTokensKeepingWhitespace(r.text);
    for (const piece of pieces) {
      const pieceLen = piece.length;
      const pStart = pos;
      const pEnd = pos + pieceLen;
      pos = pEnd;

      if (piece === "\n" || !hasSel || pEnd <= selStart || pStart >= selEnd) {
        pushSlice(piece, marks, pStart, pEnd);
        continue;
      }

      const cutPoints = [pStart];
      if (selStart > pStart && selStart < pEnd) cutPoints.push(selStart);
      if (selEnd > pStart && selEnd < pEnd) cutPoints.push(selEnd);
      cutPoints.push(pEnd);

      for (let i = 0; i < cutPoints.length - 1; i++) {
        const a = cutPoints[i];
        const b = cutPoints[i + 1];
        pushSlice(piece.slice(a - pStart, b - pStart), marks, a, b);
      }
    }
  }

  return tokens;
}

export function segmentRunsByLines(runs, selStart = -1, selEnd = -1, caretPos = -1) {
  const flat = segmentRunsForRender(runs, selStart, selEnd, caretPos);
  const lines = [[]];
  for (const tok of flat) {
    if (tok.isNewline) {
      if (tok.hasCaret) {
        lines[lines.length - 1].push({ ...tok, isNewline: false });
      }
      lines.push([]);
    } else {
      lines[lines.length - 1].push(tok);
    }
  }
  const total = runsLength(runs);
  if (caretPos === total && lines[lines.length - 1].length === 0) {
    lines[lines.length - 1].push(caretOnlyToken(total));
  }
  return lines;
}

export function createEmptyDoc(title = "Untitled Note") {
  return {
    title,
    blocks: [{ id: makeBlockId(), type: "paragraph", children: [] }],
  };
}

function headerCellRuns(c) {
  return [{ type: "text", text: `Col ${c + 1}`, ...EMPTY_MARKS, bold: true }];
}

export function createTableBlock(rows = 3, cols = 3) {
  const rCount = Math.max(2, rows);
  const cCount = Math.max(1, cols);
  const grid = [];
  for (let r = 0; r < rCount; r++) {
    const row = [];
    for (let c = 0; c < cCount; c++) {
      row.push(r === 0 ? headerCellRuns(c) : []);
    }
    grid.push(row);
  }
  return { id: makeBlockId(), type: "table", rows: grid, colWidths: Array(cCount).fill(null), cellWrap: "wrap" };
}

export function createHeaderCell(colIndex) {
  return headerCellRuns(colIndex);
}

export function getExtension(path) {
  if (!path || !path.includes(".")) return "";
  return path.split(".").pop().toLowerCase();
}

export function slugifyTitle(title) {
  const cleaned = String(title ?? "")
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 48);
  return cleaned || "note";
}

export function sanitizeAssetName(name, fallbackExt = "png") {
  const raw = String(name ?? "").split(/[\\/]/).pop() || "";
  const dot = raw.lastIndexOf(".");
  const rawExt = dot > 0 ? raw.slice(dot + 1).toLowerCase() : fallbackExt;
  const ext = ALLOWED_MEDIA_EXTS.has(rawExt) ? rawExt : fallbackExt;
  const baseRaw = dot > 0 ? raw.slice(0, dot) : raw;
  const base = baseRaw
    .replace(/^\d{2}-/, "")
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 32) || "image";
  return `${base}.${ext}`;
}

/** Associated files may use any extension, unlike media chips. */
export function sanitizeFileName(name, fallbackExt = "bin") {
  const raw = String(name ?? "").split(/[\\/]/).pop() || "";
  const dot = raw.lastIndexOf(".");
  const rawExt = dot > 0 ? raw.slice(dot + 1).toLowerCase().replace(/[^a-z0-9]/g, "") : "";
  const ext = rawExt ? rawExt.slice(0, 12) : fallbackExt;
  const baseRaw = dot > 0 ? raw.slice(0, dot) : raw;
  const base = baseRaw
    .replace(/^\d{2}-/, "")
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 32) || "file";
  return `${base}.${ext}`;
}

function uniqueName(name, used) {
  if (!used.has(name)) {
    used.add(name);
    return name;
  }
  const dot = name.lastIndexOf(".");
  const stem = dot > 0 ? name.slice(0, dot) : name;
  const ext = dot > 0 ? name.slice(dot) : "";
  let n = 2;
  let candidate = `${stem}-${n}${ext}`;
  while (used.has(candidate)) {
    n += 1;
    candidate = `${stem}-${n}${ext}`;
  }
  used.add(candidate);
  return candidate;
}

export function forEachNodeList(blocks, fn) {
  for (const b of blocks ?? []) {
    if (isTextBlock(b)) fn(b.children ?? [], b);
    else if (b?.type === "table") {
      for (const row of b.rows ?? []) for (const cell of row) fn(cell ?? [], b);
    }
  }
}

export function listImageChips(blocks) {
  const chips = [];
  forEachNodeList(blocks, list => {
    for (const n of list) if (isChip(n)) chips.push(n);
  });
  return chips;
}

export function computeChipOrdinals(blocks) {
  const map = new Map();
  listImageChips(blocks).forEach((chip, i) => map.set(chip.id, i + 1));
  return map;
}

export function computeAssetPlan(blocks) {
  const map = new Map();
  const firstByStaged = new Map();
  listImageChips(blocks).forEach((chip, i) => {
    const prefix = String(i + 1).padStart(2, "0");
    const clean = sanitizeAssetName(chip.image.assetName || chip.image.stagedName || "image.png");
    const staged = chip.image.stagedName;
    const main = staged && firstByStaged.has(staged) ? firstByStaged.get(staged) : `${prefix}-${clean}`;
    if (staged && !firstByStaged.has(staged)) firstByStaged.set(staged, main);
    const used = new Set([main]);
    const files = (chip.image.files ?? []).map((file) => {
      if (!file.stagedName) return { file, exportName: null };
      if (firstByStaged.has(file.stagedName)) return { file, exportName: firstByStaged.get(file.stagedName) };
      const cleanFile = sanitizeFileName(file.assetName || file.archivePath || "file.bin");
      const exportName = uniqueName(`${prefix}-${cleanFile}`, used);
      firstByStaged.set(file.stagedName, exportName);
      return { file, exportName };
    });
    map.set(chip.id, { main, files });
  });
  return map;
}

export function computeOrderedAssets(blocks) {
  const map = new Map();
  for (const [id, plan] of computeAssetPlan(blocks)) map.set(id, plan.main);
  return map;
}

function escapeMdAlt(text) {
  return String(text ?? "").replace(/[\r\n]+/g, " ").replace(/([\[\]])/g, "\\$1").trim();
}

export function serializeRunsToMarkdown(runs, { assetMap = null, imagePathPrefix = "assets/" } = {}) {
  const list = normalizeRuns(runs);
  let out = "";
  for (const r of list) {
    if (isChip(r)) {
      const exportName = assetMap?.get(r.id);
      if (!exportName) continue;
      const alt = escapeMdAlt(r.image.caption || r.image.assetName || "image");
      const media = r.image.media ?? "image";
      out += media === "image" ? `![${alt}](${imagePathPrefix}${exportName})` : `[${MEDIA_WORD[media]}: ${alt}](${imagePathPrefix}${exportName})`;
      continue;
    }
    let chunk = r.text;
    if (r.code) {
      chunk = `\`${chunk.replace(/`/g, "\\`")}\``;
    } else {
      if (r.link) chunk = `[${chunk}](${r.link})`;
      if (r.underline) chunk = `<u>${chunk}</u>`;
      if (r.strike) chunk = `~~${chunk}~~`;
      if (r.italic) chunk = `*${chunk}*`;
      if (r.bold) chunk = `**${chunk}**`;
    }
    out += chunk;
  }
  return out;
}

function resolveImageRef(rawRef, assetLookup) {
  const ref = String(rawRef ?? "").trim().replace(/^\.\//, "");
  return assetLookup?.get(ref) ?? assetLookup?.get(ref.split("/").pop()) ?? null;
}

export function parseInlineMarkdownToRuns(mdLine, assetLookup = null) {
  const src = String(mdLine ?? "");
  if (!src) return [];
  const runs = [];
  let i = 0;

  const pushPlain = (text, marks = EMPTY_MARKS) => {
    if (text) runs.push({ type: "text", text, ...marks });
  };
  const nested = text => parseInlineMarkdownToRuns(text, assetLookup);

  while (i < src.length) {
    if (src.startsWith("![", i)) {
      const m = /^!\[((?:\\.|[^\]])*)\]\(([^)]+)\)/.exec(src.slice(i));
      if (m) {
        const meta = resolveImageRef(m[2], assetLookup);
        if (meta) runs.push(makeImageChip(meta, m[1].replace(/\\([\[\]])/g, "$1").trim()));
        i += m[0].length;
        continue;
      }
    }
    if (src.startsWith("**", i)) {
      const close = src.indexOf("**", i + 2);
      if (close > i + 2) {
        for (const r of nested(src.slice(i + 2, close))) runs.push(isChip(r) ? r : { ...r, bold: true });
        i = close + 2;
        continue;
      }
    }
    if (src.startsWith("~~", i)) {
      const close = src.indexOf("~~", i + 2);
      if (close > i + 2) {
        for (const r of nested(src.slice(i + 2, close))) runs.push(isChip(r) ? r : { ...r, strike: true });
        i = close + 2;
        continue;
      }
    }
    if (src.startsWith("<u>", i)) {
      const close = src.indexOf("</u>", i + 3);
      if (close > i + 3) {
        for (const r of nested(src.slice(i + 3, close))) runs.push(isChip(r) ? r : { ...r, underline: true });
        i = close + 4;
        continue;
      }
    }
    if (src[i] === "`") {
      const close = src.indexOf("`", i + 1);
      if (close > i + 1) {
        pushPlain(src.slice(i + 1, close), { ...EMPTY_MARKS, code: true });
        i = close + 1;
        continue;
      }
    }
    if (src[i] === "*" && src[i + 1] !== "*") {
      const close = src.indexOf("*", i + 1);
      if (close > i + 1) {
        for (const r of nested(src.slice(i + 1, close))) runs.push(isChip(r) ? r : { ...r, italic: true });
        i = close + 1;
        continue;
      }
    }
    if (src[i] === "[") {
      const m = /^\[([^\]]+)\]\(([^)]+)\)/.exec(src.slice(i));
      if (m) {
        pushPlain(m[1], { ...EMPTY_MARKS, link: m[2].trim() });
        i += m[0].length;
        continue;
      }
    }
    let next = src.length;
    for (const tok of ["![", "**", "~~", "<u>", "`", "*", "["]) {
      const idx = src.indexOf(tok, i + 1);
      if (idx !== -1 && idx < next) next = idx;
    }
    pushPlain(src.slice(i, next), EMPTY_MARKS);
    i = next;
  }

  return normalizeRuns(runs);
}

function escapeTableCell(md) {
  return md.replace(/\|/g, "\\|").replace(/\n/g, " ").trim() || " ";
}

export function serializeToMarkdown(doc, { imagePathPrefix = "assets/", includeTitle = false } = {}) {
  const blocks = doc?.blocks ?? [];
  const assetMap = computeOrderedAssets(blocks);
  const inline = runs => serializeRunsToMarkdown(runs, { assetMap, imagePathPrefix });
  const parts = [];
  const title = String(doc?.title ?? "").trim() || "Untitled Note";
  let listNum = 0;

  for (const b of blocks) {
    if (!b) continue;
    if (b.type !== "numbered") listNum = 0;
    const pad = "  ".repeat(Math.max(0, Math.min(4, Number(b.indent) || 0)));

    if (b.type === "paragraph") {
      const md = inline(b.children).trim();
      if (md) parts.push(md);
    } else if (b.type === "heading") {
      const lvl = Math.max(1, Math.min(6, Number(b.level) || 1));
      const md = inline(b.children).trim();
      if (md) parts.push(`${"#".repeat(lvl)} ${md}`);
    } else if (b.type === "bullet") {
      parts.push(`${pad}- ${inline(b.children)}`);
    } else if (b.type === "numbered") {
      listNum += 1;
      parts.push(`${pad}${listNum}. ${inline(b.children)}`);
    } else if (b.type === "check") {
      parts.push(`${pad}- [${b.checked ? "x" : " "}] ${inline(b.children)}`);
    } else if (b.type === "quote") {
      parts.push(inline(b.children).split("\n").map(l => `> ${l}`).join("\n"));
    } else if (b.type === "codeblock") {
      parts.push(`\`\`\`\n${runsPlainText(b.children).split(CHIP_CHAR).join("")}\n\`\`\``);
    } else if (b.type === "divider") {
      parts.push("---");
    } else if (b.type === "table") {
      const rows = b.rows ?? [];
      if (!rows.length) continue;
      const cols = Math.max(1, ...rows.map(r => r.length));
      const formatRow = row => `| ${Array.from({ length: cols }, (_, c) => escapeTableCell(inline(row[c] ?? []))).join(" | ")} |`;
      parts.push([
        formatRow(rows[0]),
        `| ${Array.from({ length: cols }, () => "---").join(" | ")} |`,
        ...rows.slice(1).map(formatRow),
      ].join("\n"));
    }
  }

  let body = parts.join("\n\n");
  if (includeTitle && title && !/^#\s+/.test(body)) {
    body = body ? `# ${title}\n\n${body}` : `# ${title}`;
  }
  return body ? `${body}\n` : "";
}

function serializeNodeFile(file, exportName) {
  const { stagedName: _stagedName, stagedSize: _stagedSize, ...rest } = file ?? {};
  if (!exportName) return rest;
  const fallbackName = exportName.replace(/^\d{2}-/, "");
  return {
    ...rest,
    archivePath: `assets/${exportName}`,
    assetName: file?.assetName || fallbackName,
  };
}

function serializeNodes(list, assetPlan) {
  return normalizeRuns(list).map(n => {
    if (!isChip(n)) return n;
    const plan = assetPlan.get(n.id);
    const exportName = plan?.main || sanitizeAssetName(n.image.assetName || "image.png");
    const files = (n.image.files ?? []).map((file, index) => {
      const fileExport = plan?.files?.[index]?.exportName;
      return serializeNodeFile(file, fileExport);
    });
    const out = {
      ...(n.image.extra ?? {}),
      type: "chip",
      id: n.id,
      archivePath: `assets/${exportName}`,
      assetName: n.image.assetName || exportName,
      caption: n.image.caption || "",
      width: n.image.width || 640,
      height: n.image.height || 400,
      sizeBytes: n.image.sizeBytes || 0,
    };
    if (n.image.media && n.image.media !== "image") out.media = n.image.media;
    else delete out.media;
    if (files.length) out.files = files;
    else delete out.files;
    return out;
  });
}

export function serializeDocJson(doc) {
  const assetPlan = computeAssetPlan(doc?.blocks ?? []);
  const blocks = (doc?.blocks ?? []).map(b => {
    if (b.type === "table") {
      return {
        ...b.extra,
        id: b.id,
        type: "table",
        rows: (b.rows ?? []).map(row => row.map(cell => serializeNodes(cell, assetPlan))),
        ...(Array.isArray(b.colWidths) ? { colWidths: normalizeColumnWidths(b.colWidths) } : {}),
        ...(b.cellWrap === "wrap" || b.cellWrap === "truncate" ? { cellWrap: b.cellWrap } : {}),
      };
    }
    if (b.type === "divider") return { ...b.extra, id: b.id, type: "divider" };
    return {
      ...b.extra,
      id: b.id,
      type: b.type,
      ...(b.level ? { level: b.level } : {}),
      ...(b.indent ? { indent: b.indent } : {}),
      ...(b.type === "check" ? { checked: Boolean(b.checked) } : {}),
      children: serializeNodes(b.children, assetPlan),
    };
  });
  const version = hasMedia(doc?.blocks ?? []) ? MEDIA_DOC_JSON_VERSION : DOC_JSON_VERSION;
  return JSON.stringify({ version, title: doc?.title || "Untitled Note", blocks }, null, 2);
}

function collectChipPaths(rawBlocks) {
  const paths = new Set();
  const addList = (list) => {
    for (const raw of Array.isArray(list) ? list : []) {
      if ((raw?.type === "chip" || raw?.type === "image") && typeof raw.archivePath === "string" && raw.archivePath) paths.add(raw.archivePath);
    }
  };
  for (const raw of rawBlocks ?? []) {
    if (!raw) continue;
    if ((raw.type === "chip" || raw.type === "image") && typeof raw.archivePath === "string" && raw.archivePath) paths.add(raw.archivePath);
    if (raw.type === "table" && Array.isArray(raw.rows)) {
      for (const row of raw.rows) for (const cell of Array.isArray(row) ? row : []) addList(cell);
    } else {
      addList(raw.children ?? raw.runs);
    }
  }
  return paths;
}

function hydrateFiles(rawFiles, assetLookup, budget) {
  if (!Array.isArray(rawFiles) || !rawFiles.length) return undefined;
  const files = [];
  const seenInChip = new Set();
  for (const raw of rawFiles) {
    if (!raw || typeof raw !== "object") continue;
    const { archivePath: rawPath, assetName: rawName, stagedName: _drop, ...rest } = raw;
    const meta = assetLookup?.get(rawPath) ?? assetLookup?.get(rawName);
    const archivePath = rawPath || (meta?.assetName ? `assets/${meta.assetName}` : "");
    if (!archivePath) continue;
    if (budget.chipPaths.has(archivePath) || seenInChip.has(archivePath)) continue;
    const assetName = rawName || meta?.assetName || archivePath.split("/").pop() || "file";
    files.push({
      archivePath,
      assetName,
      ...(meta?.stagedName ? { stagedName: meta.stagedName, stagedSize: Number(meta.sizeBytes) || 0 } : {}),
      ...rest,
    });
    seenInChip.add(archivePath);
  }
  return files.length ? files : undefined;
}

function hydrateNodes(rawList, assetLookup, budget) {
  const out = [];
  for (const raw of Array.isArray(rawList) ? rawList : []) {
    if (!raw) continue;
    if (raw.type !== "chip") {
      out.push(raw);
      continue;
    }
    const meta = assetLookup?.get(raw.archivePath) ?? assetLookup?.get(raw.assetName);
    if (!meta) continue;
    const chip = makeImageChip({
      ...meta,
      media: raw.media || mediaOf(raw.archivePath || meta.assetName),
      width: meta.width || raw.width,
      height: meta.height || raw.height,
      sizeBytes: meta.sizeBytes || raw.sizeBytes,
      files: hydrateFiles(raw.files, assetLookup, budget),
      extra: chipExtraFields(raw),
    }, raw.caption);
    if (raw.id) chip.id = String(raw.id);
    chip.image.assetName = raw.assetName || meta.assetName;
    out.push(chip);
  }
  return normalizeRuns(out);
}

export function hydrateDocJson(parsed, assetLookup) {
  if (typeof parsed === "string") {
    try { parsed = JSON.parse(parsed); } catch { parsed = null; }
  }
  const rawBlocks = Array.isArray(parsed?.blocks) ? parsed.blocks : [];
  const blocks = [];
  const budget = { chipPaths: collectChipPaths(rawBlocks) };

  for (const raw of rawBlocks) {
    if (!raw) continue;
    if (raw.type === "image") {
      const chips = hydrateNodes([{ ...raw, type: "chip" }], assetLookup, budget);
      if (chips.length) blocks.push({ id: raw.id || makeBlockId(), type: "paragraph", children: chips });
      continue;
    }
    if (raw.type === "table" && Array.isArray(raw.rows)) {
      const rows = raw.rows.map(row =>
        (Array.isArray(row) ? row : []).map(cell => hydrateNodes(cell, assetLookup, budget)),
      );
      if (rows.length) blocks.push({ id: raw.id || makeBlockId(), type: "table", rows, ...tableLayoutFields(raw), ...extraFields(raw) });
      continue;
    }
    if (raw.type === "divider") {
      blocks.push({ id: raw.id || makeBlockId(), type: "divider", ...extraFields(raw) });
      continue;
    }
    if (isTextBlock(raw)) {
      blocks.push({
        id: raw.id || makeBlockId(),
        type: raw.type,
        ...(raw.level ? { level: Math.max(1, Math.min(6, Number(raw.level))) } : {}),
        ...(raw.indent ? { indent: Math.max(0, Math.min(4, Number(raw.indent))) } : {}),
        ...(raw.type === "check" ? { checked: Boolean(raw.checked) } : {}),
        children: hydrateNodes(raw.children ?? raw.runs, assetLookup, budget),
        ...extraFields(raw),
      });
    }
  }

  if (!blocks.length) blocks.push({ id: makeBlockId(), type: "paragraph", children: [] });
  return {
    title: String(parsed?.title || "").trim() || "Untitled Note",
    blocks,
  };
}

export function serializeSnapshot(doc) {
  const norm = (doc?.blocks ?? []).map(b => {
    if (b.type === "table") return { t: "tb", r: b.rows };
    if (b.type === "divider") return { t: "d" };
    return { t: b.type, l: b.level || 0, in: b.indent || 0, ch: Boolean(b.checked), r: b.children };
  });
  return JSON.stringify({ title: doc?.title || "", blocks: norm });
}

export function parseMarkdownToBlocks(markdown, assetLookup) {
  const lines = String(markdown ?? "").replace(/\r\n/g, "\n").split("\n");
  const blocks = [];
  const inline = text => parseInlineMarkdownToRuns(text, assetLookup);
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();
    if (!trimmed) { i += 1; continue; }

    if (trimmed.startsWith("```")) {
      const codeLines = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith("```")) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1;
      blocks.push({ id: makeBlockId(), type: "codeblock", children: normalizeRuns([{ text: codeLines.join("\n") }]) });
      continue;
    }

    if (/^---+$/.test(trimmed)) {
      blocks.push({ id: makeBlockId(), type: "divider" });
      i += 1;
      continue;
    }

    if (trimmed.startsWith("|") && i + 1 < lines.length && /^\|\s*[-:|\s]+\|$/.test(lines[i + 1].trim())) {
      const rows = [];
      const parsePipeRow = rowStr =>
        rowStr.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map(c => inline(c.trim()));
      rows.push(parsePipeRow(line));
      i += 2;
      while (i < lines.length && lines[i].trim().startsWith("|")) {
        rows.push(parsePipeRow(lines[i]));
        i += 1;
      }
      blocks.push({ id: makeBlockId(), type: "table", rows });
      continue;
    }

    const hMatch = /^(#{1,6})\s+(.*)$/.exec(trimmed);
    if (hMatch) {
      blocks.push({ id: makeBlockId(), type: "heading", level: hMatch[1].length, children: inline(hMatch[2]) });
      i += 1;
      continue;
    }

    const chkMatch = /^(\s*)[-*]\s+\[([ xX])\]\s+(.*)$/.exec(line);
    if (chkMatch) {
      blocks.push({
        id: makeBlockId(),
        type: "check",
        indent: Math.min(4, Math.floor(chkMatch[1].length / 2)),
        checked: chkMatch[2].toLowerCase() === "x",
        children: inline(chkMatch[3]),
      });
      i += 1;
      continue;
    }

    const ulMatch = /^(\s*)[-*]\s+(.*)$/.exec(line);
    if (ulMatch) {
      blocks.push({ id: makeBlockId(), type: "bullet", indent: Math.min(4, Math.floor(ulMatch[1].length / 2)), children: inline(ulMatch[2]) });
      i += 1;
      continue;
    }

    const olMatch = /^(\s*)\d+\.\s+(.*)$/.exec(line);
    if (olMatch) {
      blocks.push({ id: makeBlockId(), type: "numbered", indent: Math.min(4, Math.floor(olMatch[1].length / 2)), children: inline(olMatch[2]) });
      i += 1;
      continue;
    }

    const qMatch = /^>\s?(.*)$/.exec(trimmed);
    if (qMatch) {
      blocks.push({ id: makeBlockId(), type: "quote", children: inline(qMatch[1]) });
      i += 1;
      continue;
    }

    const paraLines = [line];
    i += 1;
    while (i < lines.length && lines[i].trim() && !/^(#{1,6}\s|[-*]\s|\d+\.\s|>\s|---+$|```|\|)/.test(lines[i].trim())) {
      paraLines.push(lines[i]);
      i += 1;
    }
    blocks.push({ id: makeBlockId(), type: "paragraph", children: inline(paraLines.join(" ")) });
  }

  if (!blocks.length) {
    blocks.push({ id: makeBlockId(), type: "paragraph", children: [] });
  }
  return blocks;
}

export function fitImageDimensions(width, height, maxW = 560, maxH = 340) {
  const w = Number(width) > 0 ? Number(width) : maxW;
  const h = Number(height) > 0 ? Number(height) : maxH;
  const scale = Math.min(1, maxW / w, maxH / h);
  return { w: Math.max(48, Math.round(w * scale)), h: Math.max(48, Math.round(h * scale)) };
}

function readU16BE(b, off) { return (b[off] << 8) | b[off + 1]; }
function readU16LE(b, off) { return b[off] | (b[off + 1] << 8); }
function readU32BE(b, off) { return ((b[off] << 24) | (b[off + 1] << 16) | (b[off + 2] << 8) | b[off + 3]) >>> 0; }
function readU32LE(b, off) { return (b[off] | (b[off + 1] << 8) | (b[off + 2] << 16) | (b[off + 3] << 24)) >>> 0; }

export function readImageDimensionsFromBytes(bytes, ext) {
  const fallback = { width: 640, height: 400 };
  if (!bytes || bytes.length < 16) return fallback;
  const lower = String(ext ?? "").toLowerCase();

  if (lower === "png" && bytes.length >= 24 && bytes[0] === 0x89 && bytes[1] === 0x50) {
    const w = readU32BE(bytes, 16);
    const h = readU32BE(bytes, 20);
    if (w > 0 && h > 0) return { width: w, height: h };
  }
  if (lower === "gif" && bytes.length >= 10 && bytes[0] === 0x47 && bytes[1] === 0x49) {
    const w = readU16LE(bytes, 6);
    const h = readU16LE(bytes, 8);
    if (w > 0 && h > 0) return { width: w, height: h };
  }
  if (lower === "bmp" && bytes.length >= 26 && bytes[0] === 0x42 && bytes[1] === 0x4d) {
    const w = readU32LE(bytes, 18);
    const h = Math.abs(readU32LE(bytes, 22) | 0);
    if (w > 0 && h > 0) return { width: w, height: h };
  }
  if (lower === "webp" && bytes.length >= 30 && bytes[0] === 0x52 && bytes[8] === 0x57) {
    const chunk = String.fromCharCode(bytes[12], bytes[13], bytes[14], bytes[15]);
    if (chunk === "VP8X" && bytes.length >= 30) {
      const w = 1 + (bytes[24] | (bytes[25] << 8) | (bytes[26] << 16));
      const h = 1 + (bytes[27] | (bytes[28] << 8) | (bytes[29] << 16));
      if (w > 0 && h > 0) return { width: w, height: h };
    }
    if (chunk === "VP8 " && bytes.length >= 30) {
      const w = readU16LE(bytes, 26) & 0x3fff;
      const h = readU16LE(bytes, 28) & 0x3fff;
      if (w > 0 && h > 0) return { width: w, height: h };
    }
    if (chunk === "VP8L" && bytes.length >= 25) {
      const bits = readU32LE(bytes, 21);
      const w = (bits & 0x3fff) + 1;
      const h = ((bits >> 14) & 0x3fff) + 1;
      if (w > 0 && h > 0) return { width: w, height: h };
    }
  }
  if ((lower === "jpg" || lower === "jpeg") && bytes[0] === 0xff && bytes[1] === 0xd8) {
    let i = 2;
    while (i + 9 < bytes.length) {
      if (bytes[i] !== 0xff) { i += 1; continue; }
      const marker = bytes[i + 1];
      if (marker === 0xc0 || marker === 0xc1 || marker === 0xc2) {
        const h = readU16BE(bytes, i + 5);
        const w = readU16BE(bytes, i + 7);
        if (w > 0 && h > 0) return { width: w, height: h };
        break;
      }
      if (marker === 0xd8 || marker === 0xd9 || marker === 0x00) { i += 2; continue; }
      const segLen = readU16BE(bytes, i + 2);
      if (segLen < 2) break;
      i += 2 + segLen;
    }
  }
  if (lower === "svg") {
    let txt = "";
    const limit = Math.min(bytes.length, 4096);
    for (let i = 0; i < limit; i++) txt += String.fromCharCode(bytes[i]);
    const vb = /\bviewBox\s*=\s*["']\s*[\d.-]+[\s,]+[\d.-]+[\s,]+([\d.]+)[\s,]+([\d.]+)\s*["']/i.exec(txt);
    if (vb) {
      const w = parseFloat(vb[1]);
      const h = parseFloat(vb[2]);
      if (w > 0 && h > 0) return { width: Math.round(w), height: Math.round(h) };
    }
    const wm = /\bwidth\s*=\s*["']\s*([\d.]+)/i.exec(txt);
    const hm = /\bheight\s*=\s*["']\s*([\d.]+)/i.exec(txt);
    if (wm && hm) {
      const w = parseFloat(wm[1]);
      const h = parseFloat(hm[1]);
      if (w > 0 && h > 0) return { width: Math.round(w), height: Math.round(h) };
    }
  }
  return fallback;
}
