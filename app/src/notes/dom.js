// doc.json v3 ↔ the editor's DOM (.docs/notes.md). The editor is a contenteditable whose children are
// one element per block; `blocksFromDom` also reads foreign HTML (pastes), flattening lists.

import { CHIP_CHAR, chipExtraFields, isChip, makeBlockId, makeImageChip, normalizeRuns, fitImageDimensions } from "@/notes/doc.js";
import { normalizeColumnWidths } from "@/viewers/tableWidths.js";
import { applyTableColumnWidths, applyTableCellWrap } from "@/viewers/tableDom.js";

export const LIST_TYPES = ["bullet", "numbered", "check"];
const MARK_TAGS = [["link", "a"], ["code", "code"], ["strike", "s"], ["underline", "u"], ["italic", "em"], ["bold", "strong"]];
const ZWSP = /​/g;

/** Creates the empty element for a block type. */
export function blockElement(doc, type, { level = 1, indent = 0, checked = false } = {}) {
  let el;
  if (type === "heading") el = doc.createElement(`h${Math.max(1, Math.min(6, level))}`);
  else if (LIST_TYPES.includes(type)) {
    el = doc.createElement("div");
    el.className = "nlist";
    el.dataset.type = type;
    if (indent) el.dataset.indent = String(indent);
    if (type === "check" && checked) el.dataset.checked = "true";
  } else if (type === "table") {
    el = doc.createElement("table");
    el.className = "ntable";
  } else if (type === "quote") el = doc.createElement("blockquote");
  else if (type === "codeblock") el = doc.createElement("pre");
  else if (type === "divider") {
    el = doc.createElement("hr");
    el.contentEditable = "false";
  } else el = doc.createElement("p");
  return el;
}

/** The block type of one of the editor's top-level elements. */
export function blockTypeOf(el) {
  const tag = el?.tagName;
  if (!tag) return null;
  if (/^H[1-6]$/.test(tag)) return "heading";
  if (tag === "DIV" && LIST_TYPES.includes(el.dataset.type)) return el.dataset.type;
  return { P: "paragraph", BLOCKQUOTE: "quote", PRE: "codeblock", HR: "divider", TABLE: "table" }[tag] ?? "paragraph";
}

export const isEmptyBlock = (el) => !el.textContent.replace(ZWSP, "").length && !el.querySelector(".nchip, img");

/** Image chips are atoms: one caret unit, never entered. */
export const isChipNode = (node) => node?.nodeType === 1 && node.classList.contains("nchip");

/** Appends a <br> to empty blocks so the caret has somewhere to go. */
export function ensureCaretSlot(el) {
  if (el.tagName !== "HR" && el.tagName !== "TABLE" && isEmptyBlock(el) && !el.querySelector("br")) el.append(el.ownerDocument.createElement("br"));
}

/**
 * An image chip: a non-editable inline box labelled "Imagen #N" by a CSS counter. The picture is
 * its background, shown on hover or when the note displays images inline.
 */
export function chipElement(doc, chip, token) {
  const el = doc.createElement("span");
  el.className = "nchip";
  el.contentEditable = "false";
  el.title = chip.image.caption || chip.image.assetName || "";
  const { w, h } = fitImageDimensions(chip.image.width, chip.image.height, 480, 300);
  el.style.setProperty("--w", `${w}px`);
  el.style.setProperty("--h", `${h}px`);
  Object.assign(el.dataset, {
    nodeId: chip.id,
    staged: chip.image.stagedName,
    asset: chip.image.assetName || "",
    caption: chip.image.caption || "",
    w: String(chip.image.width || 0),
    h: String(chip.image.height || 0),
    size: String(chip.image.sizeBytes || 0),
    token: token ?? "",
  });
  if (chip.image.media && chip.image.media !== "image") el.dataset.media = chip.image.media;
  if (chip.image.extra && Object.keys(chip.image.extra).length) el.dataset.extra = JSON.stringify(chip.image.extra);
  if (chip.image.files?.length) el.dataset.files = JSON.stringify(chip.image.files);
  return el;
}

/** Appends styled runs to `parent`. Newlines become <br>. */
export function appendRuns(parent, runs, token) {
  const doc = parent.ownerDocument;
  const list = runs ?? [];
  list.forEach((run, i) => {
    if (isChip(run)) {
      // WebKit cannot rest the caret before a leading non-editable atom or after a trailing one.
      if (i === 0) parent.append(doc.createTextNode("\u200b"));
      parent.append(chipElement(doc, run, token));
      const next = list[i + 1];
      if (!next || isChip(next)) parent.append(doc.createTextNode("\u200b"));
      return;
    }
    const pieces = String(run.text ?? "").split("\n");
    let node = doc.createDocumentFragment();
    pieces.forEach((piece, line) => {
      if (line) node.append(doc.createElement("br"));
      if (piece) node.append(doc.createTextNode(piece));
    });
    for (const [mark, tag] of MARK_TAGS.slice().reverse()) {
      if (!run[mark]) continue;
      const wrap = doc.createElement(tag);
      if (mark === "link") wrap.href = run.link;
      wrap.append(node);
      node = wrap;
    }
    parent.append(node);
  });
}

export function renderBlock(doc, block, token) {
  const el = blockElement(doc, block.type, block);
  el.dataset.id = block.id;
  if (block.extra) el.dataset.extra = JSON.stringify(block.extra);
  if (block.type === "divider") return el;
  if (block.type === "table") {
    const body = doc.createElement("tbody");
    for (const row of block.rows ?? []) {
      const tr = doc.createElement("tr");
      for (const cell of row) {
        const td = doc.createElement("td");
        appendRuns(td, cell, token);
        ensureCaretSlot(td);
        tr.append(td);
      }
      body.append(tr);
    }
    el.append(body);
    if (Array.isArray(block.colWidths)) {
      el.dataset.colWidths = JSON.stringify(normalizeColumnWidths(block.colWidths));
      applyTableColumnWidths(el, block.colWidths);
    }
    if (block.cellWrap === "wrap" || block.cellWrap === "truncate") {
      el.dataset.cellWrap = block.cellWrap;
      applyTableCellWrap(el, block.cellWrap);
    }
    return el;
  }
  if (block.type === "codeblock") el.textContent = (block.children ?? []).map((r) => (isChip(r) ? "" : r.text)).join("");
  else appendRuns(el, block.children, token);
  ensureCaretSlot(el);
  return el;
}

export function renderBlocks(root, blocks, token) {
  root.replaceChildren(...blocks.map((b) => renderBlock(root.ownerDocument, b, token)));
}

// ---- DOM → blocks ----

const BLOCK_TAGS = new Set(["P", "DIV", "H1", "H2", "H3", "H4", "H5", "H6", "BLOCKQUOTE", "PRE", "HR", "TABLE", "UL", "OL", "LI", "SECTION", "ARTICLE", "MAIN", "HEADER", "FOOTER", "FIGURE", "ASIDE", "NAV", "DL", "DD", "DT"]);
const isBlockNode = (n) => n.nodeType === 1 && BLOCK_TAGS.has(n.tagName);

function marksFor(el, marks) {
  const tag = el.tagName;
  const next = { ...marks };
  if (tag === "STRONG" || tag === "B") next.bold = true;
  else if (tag === "EM" || tag === "I") next.italic = true;
  else if (tag === "U" || tag === "INS") next.underline = true;
  else if (tag === "S" || tag === "STRIKE" || tag === "DEL") next.strike = true;
  else if (tag === "CODE" || tag === "KBD" || tag === "TT" || tag === "SAMP") next.code = true;
  else if (tag === "A" && el.getAttribute("href")) next.link = el.getAttribute("href");
  return next;
}

/**
 * Inline runs of an element. `opts.chip(img)` turns our image elements into chips (others are
 * dropped); `opts.foreign` collapses source whitespace like a browser would.
 */
export function runsOf(el, opts = {}) {
  const out = [];
  const walk = (node, marks) => {
    for (const child of node.childNodes) {
      if (child.nodeType === 3) {
        // WebKit turns trailing spaces into NBSP while typing; notes never store them.
        let text = child.data.replace(ZWSP, "").replace(/\u00a0/g, " ");
        if (opts.foreign) text = text.replace(/[\t\n\r ]+/g, " ");
        if (text) out.push({ type: "text", text, ...marks });
      } else if (child.nodeType === 1) {
        if (child.classList?.contains("col-resize")) continue;
        if (child.tagName === "BR") out.push({ type: "text", text: "\n", ...marks });
        else if (isChipNode(child) || child.tagName === "IMG") {
          const chip = opts.chip?.(child);
          if (chip) out.push(chip);
        } else if (isBlockNode(child)) {
          if (out.length) out.push({ type: "text", text: "\n", ...marks });
          walk(child, marks);
        } else if (child.tagName !== "STYLE" && child.tagName !== "SCRIPT") walk(child, marksFor(child, marks));
      }
    }
  };
  walk(el, {});
  const runs = normalizeRuns(out);
  const last = runs[runs.length - 1];
  if (last && !isChip(last) && last.text.endsWith("\n")) {
    last.text = last.text.replace(/\n+$/, "");
    if (!last.text) runs.pop();
  }
  if (opts.foreign && runs[0] && !isChip(runs[0])) {
    runs[0].text = runs[0].text.replace(/^ +/, "");
    if (!runs[0].text) runs.shift();
  }
  return runs;
}

function parseDatasetJson(raw) {
  try {
    const parsed = raw ? JSON.parse(raw) : null;
    return parsed && typeof parsed === "object" ? parsed : null;
  } catch {
    return null;
  }
}

/** The chip an editor image stands for, when it belongs to the note `token`. */
export function chipFromImage(img, token) {
  if (!img.classList.contains("nchip") || !img.dataset.staged || (token != null && img.dataset.token !== token)) return null;
  const rawExtra = parseDatasetJson(img.dataset.extra);
  const extra = rawExtra && !Array.isArray(rawExtra) ? chipExtraFields(rawExtra) : undefined;
  const files = parseDatasetJson(img.dataset.files);
  const chip = makeImageChip({
    assetName: img.dataset.asset || "image.png",
    stagedName: img.dataset.staged,
    relPath: img.dataset.staged,
    width: Number(img.dataset.w) || 0,
    height: Number(img.dataset.h) || 0,
    sizeBytes: Number(img.dataset.size) || 0,
    media: img.dataset.media || "image",
    ...(Array.isArray(files) && files.length ? { files } : {}),
    ...(extra ? { extra } : {}),
  }, img.dataset.caption || "");
  if (img.dataset.nodeId) chip.id = img.dataset.nodeId;
  return chip;
}

function idOf(el, assign) {
  if (el.dataset?.id) return el.dataset.id;
  const id = makeBlockId();
  if (assign) el.dataset.id = id;
  return id;
}

function extraOf(el) {
  try { return el.dataset?.extra ? { extra: JSON.parse(el.dataset.extra) } : {}; } catch { return {}; }
}

/**
 * Blocks of a container: the editor itself or a parsed paste. `assignIds` writes new ids back to
 * the elements so they stay stable between serializations.
 */
export function blocksFromDom(root, { token = null, foreign = false, assignIds = false } = {}) {
  const blocks = [];
  const opts = { foreign, chip: (img) => chipFromImage(img, token) };
  let loose = [];

  const push = (block) => { blocks.push(block); };
  const flushLoose = () => {
    if (!loose.length) return;
    const holder = root.ownerDocument.createElement("p");
    loose.forEach((n) => holder.append(n.cloneNode(true)));
    loose = [];
    const children = runsOf(holder, opts);
    if (children.length || !foreign) push({ id: makeBlockId(), type: "paragraph", children });
  };

  const visit = (el, indent, listType) => {
    const tag = el.tagName;
    const type = blockTypeOf(el);
    if (tag === "UL" || tag === "OL") {
      for (const child of el.children) visit(child, indent, tag === "OL" ? "numbered" : "bullet");
      return;
    }
    if (tag === "LI") {
      const box = [...el.querySelectorAll("input")].find((n) => n.type === "checkbox" && n.closest("li") === el);
      const nestedLists = [...el.children].filter((n) => n.tagName === "UL" || n.tagName === "OL");
      const inner = el.cloneNode(true);
      [...inner.children].filter((n) => n.tagName === "UL" || n.tagName === "OL").forEach((n) => n.remove());
      const kind = box ? "check" : listType ?? "bullet";
      push({ id: makeBlockId(), type: kind, ...(indent ? { indent: Math.min(4, indent) } : {}), ...(kind === "check" ? { checked: box.checked || box.hasAttribute("checked") } : {}), children: runsOf(inner, opts) });
      for (const nested of nestedLists) visit(nested, indent + 1, nested.tagName === "OL" ? "numbered" : "bullet");
      return;
    }
    if (tag === "HR") return push({ id: idOf(el, assignIds), type: "divider", ...extraOf(el) });
    if (tag === "TABLE") {
      const rows = [...el.querySelectorAll("tr")].map((tr) => [...tr.children].map((cell) => runsOf(cell, opts)));
      if (rows.length) {
        const layout = {};
        if (el.dataset?.colWidths) {
          try {
            const parsed = JSON.parse(el.dataset.colWidths);
            if (Array.isArray(parsed)) layout.colWidths = normalizeColumnWidths(parsed);
          } catch {}
        }
        if (el.dataset?.cellWrap === "wrap" || el.dataset?.cellWrap === "truncate") layout.cellWrap = el.dataset.cellWrap;
        push({ id: idOf(el, assignIds), type: "table", rows, ...layout, ...extraOf(el) });
      }
      return;
    }
    if (tag === "PRE") return push({ id: idOf(el, assignIds), type: "codeblock", children: normalizeRuns([{ type: "text", text: el.textContent.replace(ZWSP, "").replace(/\n$/, "") }]), ...extraOf(el) });
    const hasBlockChildren = [...el.children].some(isBlockNode);
    if (hasBlockChildren && tag !== "BLOCKQUOTE") {
      const before = loose;
      loose = [];
      for (const child of el.childNodes) {
        if (isBlockNode(child)) { flushLoose(); visit(child, indent, listType); }
        else if (child.nodeType !== 3 || child.data.trim()) loose.push(child);
      }
      flushLoose();
      loose = before;
      return;
    }
    const base = { id: idOf(el, assignIds), type, ...extraOf(el) };
    if (type === "heading") base.level = Number(tag.slice(1));
    if (LIST_TYPES.includes(type)) {
      const level = Number(el.dataset.indent) || 0;
      if (level) base.indent = Math.min(4, level);
      if (type === "check") base.checked = el.dataset.checked === "true";
    }
    const children = runsOf(el, opts);
    if (foreign && !children.length && type === "paragraph") return;
    push({ ...base, children });
  };

  for (const node of root.childNodes) {
    if (isBlockNode(node)) {
      flushLoose();
      visit(node, 0, null);
    } else if (node.nodeType === 1 || (node.nodeType === 3 && (node.data.trim() || !foreign))) {
      if (node.nodeType === 3 && !node.data.replace(ZWSP, "").length) continue;
      loose.push(node);
    }
  }
  flushLoose();
  if (!blocks.length) blocks.push({ id: makeBlockId(), type: "paragraph", children: [] });
  return blocks;
}

/** Plain text of a block's runs, with chips as CHIP_CHAR (for live markdown checks). */
export const plainText = (runs) => runs.map((r) => (isChip(r) ? CHIP_CHAR : r.text)).join("");

const isZwspOnly = (node) => node?.nodeType === 3 && !node.data.replace(ZWSP, "").length;

/**
 * Finds a `.nchip` immediately adjacent to `(container, offset)` inside `block` in direction
 * `dir` (-1 for Backspace, 1 for Delete), treating zero-width caret-slot text nodes as transparent.
 */
export function adjacentChip(block, container, offset, dir) {
  if (!block || !container || !block.contains(container)) return null;
  let cur;
  if (container.nodeType === 3) {
    const slice = dir < 0 ? container.data.slice(0, offset) : container.data.slice(offset);
    if (slice.replace(ZWSP, "").length) return null;
    cur = container;
  } else {
    const child = dir < 0 ? container.childNodes[offset - 1] : container.childNodes[offset];
    if (child) return inspectNode(child, block, dir);
    cur = container;
  }
  while (cur && cur !== block) {
    const sib = dir < 0 ? cur.previousSibling : cur.nextSibling;
    if (sib) return inspectNode(sib, block, dir);
    cur = cur.parentNode;
  }
  return null;
}

function inspectNode(node, block, dir) {
  let cur = node;
  while (cur) {
    if (isChipNode(cur)) return cur;
    if (cur.nodeType === 3) {
      if (!isZwspOnly(cur)) return null;
    } else if (cur.nodeType === 1) {
      if (cur.tagName === "BR" || cur.tagName === "IMG") return null;
      const edge = dir < 0 ? cur.lastChild : cur.firstChild;
      if (edge) { cur = edge; continue; }
    }
    let next = dir < 0 ? cur.previousSibling : cur.nextSibling;
    while (!next && cur.parentNode && cur.parentNode !== block) {
      cur = cur.parentNode;
      next = dir < 0 ? cur.previousSibling : cur.nextSibling;
    }
    cur = next;
  }
  return null;
}

/** Removes `chip` from `block`, cleans up orphaned zero-width caret slots, and returns a caret spot. */
export function removeChipNode(chip, block) {
  const prev = chip.previousSibling;
  const next = chip.nextSibling;
  chip.remove();
  if (isZwspOnly(prev) && !isChipNode(prev.previousSibling)) prev.remove();
  if (isZwspOnly(next) && (!isChipNode(next.nextSibling) || (prev?.parentNode && isZwspOnly(prev)))) next.remove();
  ensureCaretSlot(block);
  if (next?.parentNode && next.nodeType === 3) return { node: next, offset: 0 };
  if (prev?.parentNode && prev.nodeType === 3) return { node: prev, offset: prev.data.length };
  return { node: block, offset: 0 };
}
