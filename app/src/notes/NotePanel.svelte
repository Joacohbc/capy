<script>
  import { openUrl } from "@/lib/links.js";
  // .capynote editor (.docs/notes.md): a contenteditable with one element per block. The DOM is the
  // live state; doc.json is produced from it for saving, drafts and history checkpoints.
  import { onDestroy, onMount, tick } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { getCurrentWebview, openDialog, saveDialog } from "@/lib/window.js";
  import { readImage, readText, writeText } from "@/lib/clipboard.js";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { MIME, extensionOf } from "@/viewers/kinds.js";
  import {
    ALLOWED_IMAGE_EXTS, ALLOWED_MEDIA_EXTS, AUDIO_EXTS, MAX_DOC_JSON_VERSION, MAX_TEXT_CHARS, MEDIA_DOC_JSON_VERSION, VIDEO_EXTS, hasMedia, isReadOnlyVersion, mediaOf, computeAssetPlan, computeOrderedAssets, createTableBlock, fitImageDimensions, hydrateDocJson, parseMetaJson,
    listImageChips, makeBlockId, makeImageChip, parseMarkdownToBlocks, readImageDimensionsFromBytes, sanitizeAssetName, serializeDocJson,
    serializeToMarkdown, slugifyTitle, thresholdWarnings,
  } from "@/notes/doc.js";
  import { AUTO_PAIRS, detectInlineAutoformat, isEmptyAutoPair, isOvertypeCloser, planPaste, shouldAutoClose } from "@/notes/editing.js";
  import { LIST_TYPES, adjacentChip, appendRuns, blockElement, blockTypeOf, blocksFromDom, chipElement, ensureCaretSlot, isChipNode, isEmptyBlock, removeChipNode, renderBlock, renderBlocks, runsOf } from "@/notes/dom.js";
  import { COLUMN_STEP, COLUMN_STEP_LARGE, fitTruncateWidths, hasFixedWidths, materializeColumnWidths, resetColumn, resizeColumn } from "@/viewers/tableWidths.js";
  import { applyTableColumnWidths, applyTableCellWrap, clearResizeFocus, columnIndexOfCell, ensureColumnHandles, handleForColumn, handleTableTooltipHover, measureColumnWidths, measureNaturalColumnWidths, readTableWidths, snapshotInnerHtml, writeTableWidths } from "@/viewers/tableDom.js";
  import { t } from "@/lib/i18n.js";
  import Icon from "@/lib/Icon.svelte";

  let {
    panelId,
    path,
    remoteHost = null,
    relativePath = path,
    controls = null,
    zoom = 1,
    onDirty = () => {},
    onFocusRequest = () => {},
    onNotice = () => {},
    onOpenPath = () => {},
    onPath = () => {},
    onSendToAgent = null,
    onConfirm = null,
    defaultDir = "",
  } = $props();

  const untitled = $derived(!path);

  const UNDO_MAX = 200;
  const UNDO_MAX_BYTES = 4 * 1024 * 1024;
  const COALESCE_MS = 500;
  const CHECKPOINT_MS = 700;
  const PASTE_COLLAPSE_LINES = 8;
  const PASTE_COLLAPSE_CHARS = 1200;
  const MARK_COMMANDS = { bold: "bold", italic: "italic", underline: "underline", strike: "strikeThrough" };

  let root = $state();
  let fmtEl = $state();
  let fmtCanLeft = $state(false);
  let fmtCanRight = $state(false);
  let loading = $state(true);
  let error = $state("");
  let readOnly = $state(false);
  let title = $state("");
  let dirty = $state(false);
  let saving = $state(false);
  let historyOn = $state(false);
  let history = $state({ commits: [], current: null, undo: null, redo: null, total: 0 });
  let historyError = $state("");
  let showHistory = $state(false);
  let showExport = $state(false);
  let linkBar = $state(null);
  let chipBar = $state(null);
  let tableActive = $state(false);
  let tableWrap = $state("wrap");
  let stopColDrag = null;
  let columnResizeReturn = null;
  let lastTableCursor = null;
  let resizeObserver = null;
  let resizeFrame = 0;
  const observedWidths = new WeakMap();
  let active = $state({ type: "paragraph", level: 0, bold: false, italic: false, underline: false, strike: false, code: false, link: false });
  let canUndo = $state(false);
  let preview = $state(null);
  let showAttachments = $state(false);
  let attachments = $state([]);
  let bigImages = $state(readBig());

  function readBig() {
    try { return localStorage.getItem("capy.note.bigImages") === "1"; } catch { return false; }
  }

  function toggleBig() {
    bigImages = !bigImages;
    try { localStorage.setItem("capy.note.bigImages", bigImages ? "1" : "0"); } catch {}
  }
  let canRedo = $state(false);

  let stageDir = "";
  let meta = {};
  let savedJson = "";
  let checkpointJson = "";
  let lastAction = "Editar";
  let changeTimer = null;
  let undoStack = [];
  let redoStack = [];
  let savedRange = null;
  const imageUrls = new Map();
  let stopDrop = null;

  const token = $derived(panelId);
  const fileStem = $derived(((path ?? "").split("/").pop() ?? "").replace(/\.capynote$/i, ""));

  // ---- document ----

  function currentDoc() {
    return { title: title.trim() || fileStem || "Untitled Note", blocks: blocksFromDom(root, { token, assignIds: true }) };
  }

  function payloadOf(doc) {
    const plan = computeAssetPlan(doc.blocks);
    const seen = new Set();
    const seenStaged = new Set();
    const assets = [];
    const addAsset = (stagedName, exportName) => {
      if (!stagedName || !exportName || seen.has(exportName) || seenStaged.has(stagedName)) return;
      seen.add(exportName);
      seenStaged.add(stagedName);
      assets.push({ stagedName, exportName });
    };
    for (const chip of listImageChips(doc.blocks)) {
      const chipPlan = plan.get(chip.id);
      addAsset(chip.image.stagedName, chipPlan?.main);
      for (const [index, file] of (chip.image.files ?? []).entries()) {
        addAsset(file.stagedName, chipPlan?.files?.[index]?.exportName);
      }
    }
    const version = hasMedia(doc.blocks) ? Math.max(Number(meta.version) || 0, MEDIA_DOC_JSON_VERSION) : meta.version;
    const payloadMeta = version ? { ...meta, version } : meta;
    return { markdown: serializeToMarkdown(doc, { imagePathPrefix: "assets/" }), docJson: serializeDocJson(doc), meta: JSON.stringify(payloadMeta ?? {}), title: doc.title, assets };
  }

  function thresholdDetail(warnings) {
    const mb = (bytes) => (bytes / (1024 * 1024)).toFixed(1);
    return warnings.map((w) => {
      if (w.key === "attachments") return t("Adjuntos: {n} (umbral {limit})", { n: w.n, limit: w.limit });
      if (w.key === "fileSize") return t("{name}: {mb} MB (umbral {limit} MB)", { name: w.name, mb: mb(w.bytes), limit: w.limit / (1024 * 1024) });
      if (w.key === "noteSize") return t("Tamaño total: {mb} MB (umbral {limit} MB)", { mb: mb(w.bytes), limit: w.limit / (1024 * 1024) });
      if (w.key === "blocks") return t("Bloques: {n} (umbral {limit})", { n: w.n, limit: w.limit });
      if (w.key === "tableRows") return t("Filas de tabla: {n} (umbral {limit})", { n: w.n, limit: w.limit });
      if (w.key === "tableCols") return t("Columnas de tabla: {n} (umbral {limit})", { n: w.n, limit: w.limit });
      if (w.key === "chars") return t("Caracteres: {n} (umbral {limit})", { n: w.n, limit: w.limit });
      return "";
    }).filter(Boolean).join("\n");
  }

  function askUserConfirm(request) {
    if (!onConfirm) return Promise.resolve(false);
    return new Promise((resolve) => onConfirm({
      message: request.message,
      detail: request.detail ?? "",
      action: request.action,
      run: () => resolve(true),
      cancel: () => resolve(false),
    }));
  }

  function saveRange() {
    return selection()?.getRangeAt(0).cloneRange() ?? null;
  }

  function restoreRange(saved) {
    root?.focus();
    if (!saved) return;
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(saved);
  }

  async function confirmThresholds(warnings) {
    if (!warnings.length) return true;
    const saved = saveRange();
    const ok = await askUserConfirm({
      message: t("La nota supera un umbral de aviso"),
      detail: thresholdDetail(warnings),
      action: t("Continuar"),
    });
    if (ok) restoreRange(saved);
    return ok;
  }

  function currentAssetBytes() {
    let total = 0;
    for (const el of root?.querySelectorAll(".nchip") ?? []) {
      total += Number(el.dataset.size) || 0;
      try {
        const files = JSON.parse(el.dataset.files || "[]");
        if (Array.isArray(files)) for (const file of files) total += Number(file.stagedSize) || 0;
      } catch {}
    }
    return total;
  }

  function totalTextChars() {
    return root ? root.textContent.replace(/\u200b/g, "").length : 0;
  }

  async function inspectBeforeOpen() {
    if (!path) return true;
    let info;
    try {
      info = await invoke("note_inspect", { token, path, host: remoteHost });
    } catch {
      return true;
    }
    if (!info?.warnings?.length) return true;
    const detail = [
      t("Archivos: {n}", { n: info.entries }),
      t("Comprimido: {size}", { size: fmtSize(Number(info.compressedBytes) || 0) }),
      t("Descomprimido: {size}", { size: fmtSize(Number(info.uncompressedBytes) || 0) }),
      info.largest?.name ? t("Archivo más grande: {name} ({size})", { name: info.largest.name, size: fmtSize(Number(info.largest.bytes) || 0) }) : "",
      ...info.warnings,
    ].filter(Boolean).join("\n");
    return askUserConfirm({
      message: t("La nota supera umbrales de aviso"),
      detail,
      action: t("Abrir igual"),
    });
  }

  function show(blocks) {
    renderBlocks(root, blocks, token);
    loadImages();
    decorate();
    decorateTables();
  }

  function tableAvailableWidth(table) {
    const host = table?.closest?.(".doc") ?? table?.parentElement;
    const rect = host?.getBoundingClientRect?.();
    const width = rect && rect.width > 0 ? rect.width : host?.clientWidth ?? 0;
    if (!(width > 0)) return 0;
    const style = host ? getComputedStyle(host) : null;
    const pad = style ? (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0) : 0;
    return Math.max(0, width - pad);
  }

  function fittedTruncateWidths(table) {
    const { headers, contents } = measureNaturalColumnWidths(table);
    return fitTruncateWidths(contents, headers, tableAvailableWidth(table));
  }

  function decorateTables() {
    if (!root) return;
    clearResizeFocus(root);
    for (const table of root.querySelectorAll("table")) {
      if (readOnly) {
        for (const handle of table.querySelectorAll(".col-resize")) handle.remove();
      } else {
        ensureColumnHandles(table, { label: t("Redimensionar columna") });
      }
      const widths = readTableWidths(table);
      const truncate = table.dataset.cellWrap === "truncate";
      if (truncate && !hasFixedWidths(widths)) applyTableColumnWidths(table, fittedTruncateWidths(table));
      else applyTableColumnWidths(table, widths ?? []);
      applyTableCellWrap(table, truncate ? "truncate" : "wrap");
    }
  }

  /** Big pastes are code blocks tagged `paste`; they fold. */
  const isPaste = (el) => {
    if (el?.tagName !== "PRE" || !el.dataset.extra) return false;
    try { return JSON.parse(el.dataset.extra).paste === true; } catch { return false; }
  };

  function decorate() {
    for (const pre of root.querySelectorAll("pre[data-extra]")) {
      if (!isPaste(pre)) continue;
      const text = pre.textContent;
      pre.dataset.lines = String(text.split("\n").length);
      pre.title = pre.dataset.open === "true" ? "" : text.slice(0, 600);
      pre.contentEditable = pre.dataset.open === "true" ? "true" : "false";
    }
  }

  function togglePaste(pre) {
    if (pre.dataset.open === "true") delete pre.dataset.open;
    else pre.dataset.open = "true";
    decorate();
  }

  function lookupOf(assets) {
    const map = new Map();
    for (const a of assets ?? []) {
      const entry = { assetName: a.assetName, stagedName: a.stagedName, relPath: a.stagedName, width: 0, height: 0, sizeBytes: a.sizeBytes };
      map.set(a.archivePath, entry);
      map.set(a.assetName, entry);
    }
    return map;
  }

  function docFromContents(contents) {
    const lookup = lookupOf(contents.assets);
    if (contents.docJson) return hydrateDocJson(contents.docJson, lookup);
    return { title: contents.title, blocks: parseMarkdownToBlocks(contents.markdown || "", lookup) };
  }

  async function load() {
    try {
      if (!(await inspectBeforeOpen())) {
        await invoke("note_discard_cached", { token }).catch(() => {});
        error = t("Se canceló la apertura de la nota.");
        onNotice(error);
        loading = false;
        return;
      }
      const opened = await invoke("note_open", { token, path: path ?? "", host: remoteHost });
      stageDir = opened.stageDir;
      const draft = typeof opened.draft === "string" ? JSON.parse(opened.draft) : opened.draft;
      const future = (draft
        ? isReadOnlyVersion(draft.savedJson, draft.meta)
        : opened.contents ? Number(opened.contents.sourceVersion) > MAX_DOC_JSON_VERSION : false)
        || Number(opened.sourceVersion) > MAX_DOC_JSON_VERSION;
      readOnly = future;
      historyOn = opened.history && !readOnly;
      historyError = opened.historyError ?? "";
      if (historyError) onNotice(t("historial: {error}", { error: historyError }));
      if (draft) {
        const d = draft;
        meta = d.meta ?? {};
        title = d.title ?? "";
        savedJson = d.savedJson ?? "";
        show(d.doc?.blocks ?? []);
      } else if (!opened.contents) {
        meta = {};
        title = "";
        show([{ id: makeBlockId(), type: "paragraph", children: [] }]);
        savedJson = serializeDocJson(currentDoc());
        tick().then(() => { root?.focus(); placeCaret(root?.firstElementChild, 0); });
      } else {
        meta = parseMetaJson(opened.contents.meta);
        const doc = docFromContents(opened.contents);
        title = opened.contents.title || (doc.title !== "Untitled Note" ? doc.title : "") || fileStem;
        show(doc.blocks);
        savedJson = serializeDocJson(currentDoc());
      }
      checkpointJson = "";
      loading = false;
      if (!readOnly) await flush();
      if (historyOn) {
        try {
          history = await invoke("note_history", { token });
          historyError = "";
        } catch (e) {
          historyError = String(e);
          history = { commits: [], current: null, undo: null, redo: null, total: 0 };
          if (!opened.historyError) onNotice(t("historial: {error}", { error: historyError }));
        }
      }
    } catch (e) {
      error = String(e);
      loading = false;
    }
  }

  function setDirty(value) {
    if (dirty === value) return;
    dirty = value;
    onDirty(value);
  }

  /** A vertical wheel over the formatting row scrolls it sideways. */
  function scrollSideways(e) {
    const el = e.currentTarget;
    if (el.scrollWidth <= el.clientWidth || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    e.preventDefault();
    el.scrollLeft += e.deltaY;
  }

  function changed(label = "Editar") {
    if (readOnly) return;
    lastAction = t(label);
    setDirty(true);
    clearTimeout(changeTimer);
    changeTimer = setTimeout(flush, CHECKPOINT_MS);
  }

  async function flush() {
    clearTimeout(changeTimer);
    if (!root || readOnly) return;
    const doc = currentDoc();
    const json = serializeDocJson(doc);
    const isDirty = json !== savedJson;
    setDirty(isDirty);
    invoke("note_draft", { token, draft: isDirty ? JSON.stringify({ path: path ?? "", doc, meta, title, savedJson }) : null }).catch(() => {});
    if (historyOn && !historyError && json !== checkpointJson) {
      checkpointJson = json;
      history = await invoke("note_checkpoint", { token, payload: payloadOf(doc), message: lastAction })
        .then((next) => { historyError = ""; return next; })
        .catch((e) => { onNotice(t("historial: {error}", { error: e })); return history; });
    }
  }

  /** Untitled notes ask where to go; the staging folder (images, history) moves with them. */
  async function chooseTarget(doc) {
    const name = `${(title.trim() && slugifyTitle(title.trim())) || t("sin-titulo")}.capynote`;
    const chosen = await saveDialog({ title: t("Guardar nota"), defaultPath: defaultDir ? `${defaultDir}/${name}` : name, filters: [{ name: t("Nota de capy"), extensions: ["capynote"] }] });
    if (!chosen) return null;
    return /\.capynote$/i.test(chosen) ? chosen : `${chosen}.capynote`;
  }

  async function save() {
    if (saving || loading || error || readOnly) return;
    saving = true;
    try {
      clearTimeout(changeTimer);
      const doc = currentDoc();
      const target = untitled ? await chooseTarget(doc) : path;
      if (!target) return;
      const payload = payloadOf(doc);
      history = await invoke("note_save", { token, path: target, payload, host: remoteHost });
      historyError = "";
      savedJson = payload.docJson;
      checkpointJson = payload.docJson;
      setDirty(false);
      if (untitled) {
        onNotice(t("Nota guardada en {path}", { path: target }));
        onPath(target);
      }
    } catch (e) {
      onNotice(t("No se pudo guardar: {error}", { error: e }));
    } finally {
      saving = false;
    }
  }

  export function isDirty() {
    return dirty;
  }

  export function saveNow() {
    return save();
  }

  export function discard() {
    clearTimeout(changeTimer);
    dirty = false;
  }

  // ---- images ----

  async function urlFor(staged) {
    if (!imageUrls.has(staged)) {
      imageUrls.set(staged, invoke("file_bytes", { path: `${stageDir}/assets/${staged}` }).then((buffer) => {
        const bytes = new Uint8Array(buffer);
        const ext = extensionOf(staged);
        const dims = mediaOf(staged) === "image" ? readImageDimensionsFromBytes(bytes.subarray(0, 65536), ext) : { width: 0, height: 0 };
        return { url: URL.createObjectURL(new Blob([bytes], { type: MIME[ext] ?? "application/octet-stream" })), dims };
      }));
    }
    return imageUrls.get(staged);
  }

  function loadImages() {
    for (const chip of root.querySelectorAll(".nchip:not([data-media])")) {
      urlFor(chip.dataset.staged).then(({ url, dims }) => {
        chip.style.setProperty("--img", `url("${url}")`);
        if (!Number(chip.dataset.w)) {
          chip.dataset.w = String(dims.width);
          chip.dataset.h = String(dims.height);
          const fit = fitImageDimensions(dims.width, dims.height, 480, 300);
          chip.style.setProperty("--w", `${fit.w}px`);
          chip.style.setProperty("--h", `${fit.h}px`);
        }
      }).catch(() => chip.classList.add("broken"));
    }
  }

  async function insertImages(staged, { skipConfirm = false } = {}) {
    if (readOnly || !staged.length) return false;
    const count = root.querySelectorAll(".nchip").length;
    const beforeBytes = currentAssetBytes();
    const newBytes = staged.reduce((n, s) => n + (Number(s.sizeBytes) || 0), 0);
    const warnings = thresholdWarnings(
      { attachments: count, totalBytes: beforeBytes },
      {
        attachments: count + staged.length,
        files: staged.map((s) => ({ name: s.assetName, bytes: Number(s.sizeBytes) || 0 })),
        totalBytes: beforeBytes + newBytes,
      },
    );
    if (!skipConfirm && !(await confirmThresholds(warnings))) {
      await invoke("note_discard_staged", { token, names: staged.map((s) => s.stagedName).filter(Boolean) }).catch(() => {});
      return false;
    }
    record("image");
    const frag = document.createDocumentFragment();
    for (const s of staged) {
      const { dims } = await urlFor(s.stagedName);
      const chip = makeImageChip({ assetName: s.assetName, stagedName: s.stagedName, relPath: s.stagedName, width: dims.width, height: dims.height, sizeBytes: s.sizeBytes, media: mediaOf(s.assetName) });
      frag.append(chipElement(document, chip, token));
    }
    insertFragment(frag);
    loadImages();
    changed(staged.every((s) => mediaOf(s.assetName) === "image") ? "Imagen" : "Adjunto");
    return true;
  }

  function stagedFileWarnings(files) {
    const count = root.querySelectorAll(".nchip").length;
    const beforeBytes = currentAssetBytes();
    const total = files.reduce((n, f) => n + (Number(f.bytes) || 0), 0);
    return thresholdWarnings(
      { attachments: count, totalBytes: beforeBytes },
      { attachments: count + files.length, files, totalBytes: beforeBytes + total },
    );
  }

  async function stagePaths(paths) {
    if (readOnly) return;
    const staged = [];
    for (const p of paths) {
      const ext = extensionOf(p);
      if (!ALLOWED_MEDIA_EXTS.has(ext)) { onNotice(t("{name}: formato no soportado", { name: p.split("/").pop() })); continue; }
      const assetName = sanitizeAssetName(p.split("/").pop(), ext);
      try {
        const res = await invoke("note_stage_file", { token, path: p, name: assetName });
        staged.push({ ...res, assetName });
      } catch (e) {
        onNotice(String(e));
      }
    }
    await insertImages(staged);
  }

  async function stageBlob(blob, name) {
    const fromName = extensionOf(name ?? "");
    const fromType = (blob.type.split("/")[1] ?? "png").replace("jpeg", "jpg").replace("svg+xml", "svg").replace("quicktime", "mov").replace("mpeg", "mp3").replace("x-m4a", "m4a");
    const ext = ALLOWED_MEDIA_EXTS.has(fromName) ? fromName : fromType;
    const assetName = sanitizeAssetName(name || `clipboard.${ext}`, ext);
    const bytes = new Uint8Array(await blob.arrayBuffer());
    const res = await invoke("note_stage_bytes", bytes, { headers: { token, name: assetName } });
    return { ...res, assetName };
  }

  /** The native dialog steals focus; WebKit then restores an older caret, so keep ours. */
  async function pickImages() {
    const saved = selection()?.getRangeAt(0).cloneRange();
    const picked = await openDialog({ multiple: true, title: t("Insertar imágenes, video o audio"), filters: [
      { name: t("Imágenes, video y audio"), extensions: [...ALLOWED_MEDIA_EXTS] },
      { name: t("Imágenes"), extensions: [...ALLOWED_IMAGE_EXTS] },
      { name: t("Video"), extensions: [...VIDEO_EXTS] },
      { name: t("Audio"), extensions: [...AUDIO_EXTS] },
    ] }).catch(() => null);
    root.focus();
    await new Promise((resolve) => setTimeout(resolve, 80));
    if (saved) {
      const sel = getSelection();
      sel.removeAllRanges();
      sel.addRange(saved);
    }
    if (picked) await stagePaths(Array.isArray(picked) ? picked : [picked]);
  }

  // ---- selection ----

  function topOf(node) {
    while (node && node.parentNode !== root) node = node.parentNode;
    return node ?? null;
  }

  function selection() {
    const sel = getSelection();
    return sel?.rangeCount && root?.contains(sel.anchorNode) ? sel : null;
  }

  function unitsOf(node) {
    if (node.nodeType === 3) return node.data.length;
    if (node.nodeName === "BR" || node.nodeName === "IMG" || isChipNode(node)) return 1;
    let n = 0;
    for (const c of node.childNodes) n += unitsOf(c);
    return n;
  }

  function offsetIn(block, node, offset) {
    const range = document.createRange();
    range.setStart(block, 0);
    range.setEnd(node, offset);
    return unitsOf(range.cloneContents());
  }

  function pointAt(block, units) {
    const walker = document.createTreeWalker(block, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
    let node = walker.nextNode();
    while (node) {
      if (node.nodeType === 1 && node.parentElement?.closest?.(".nchip")) { node = walker.nextNode(); continue; }
      if (node.nodeType === 3) {
        if (units <= node.data.length) return [node, units];
        units -= node.data.length;
      } else if (node.nodeName === "BR" || node.nodeName === "IMG" || isChipNode(node)) {
        const index = [...node.parentNode.childNodes].indexOf(node);
        if (units === 0) return [node.parentNode, index];
        units -= 1;
        if (units === 0 && node.nodeName !== "BR") return [node.parentNode, index + 1];
      }
      node = walker.nextNode();
    }
    return [block, block.childNodes.length];
  }

  function saveSel() {
    const sel = selection();
    if (!sel) return null;
    const point = (node, offset) => {
      const block = topOf(node);
      return block ? [[...root.children].indexOf(block), offsetIn(block, node, offset)] : null;
    };
    return { a: point(sel.anchorNode, sel.anchorOffset), f: point(sel.focusNode, sel.focusOffset) };
  }

  function restoreSel(saved) {
    if (!saved?.a) return;
    const resolve = ([index, units]) => {
      const block = root.children[Math.min(index, root.children.length - 1)];
      return block ? pointAt(block, units) : [root, 0];
    };
    const [an, ao] = resolve(saved.a);
    const [fn, fo] = resolve(saved.f ?? saved.a);
    getSelection().setBaseAndExtent(an, ao, fn, fo);
  }

  function placeCaret(node, offset = 0) {
    const range = document.createRange();
    range.setStart(node, offset);
    range.collapse(true);
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
  }

  function selectedBlocks() {
    const sel = selection();
    if (!sel) return [];
    const range = sel.getRangeAt(0);
    const first = topOf(range.startContainer);
    const last = topOf(range.endContainer);
    if (!first) return [];
    const out = [];
    for (let el = first; el; el = el.nextElementSibling) {
      out.push(el);
      if (el === last) break;
    }
    return out;
  }

  const caretBlock = () => { const sel = selection(); return sel ? topOf(sel.anchorNode) : null; };

  function atBlockStart(block) {
    const sel = selection();
    if (!sel?.isCollapsed) return false;
    const range = document.createRange();
    range.setStart(block, 0);
    range.setEnd(sel.anchorNode, sel.anchorOffset);
    const frag = range.cloneContents();
    return !frag.textContent.replace(/\u200b/g, "").length && !frag.querySelector(".nchip, img, br");
  }

  function textBeforeCaret(block) {
    const sel = selection();
    const range = document.createRange();
    range.setStart(block, 0);
    range.setEnd(sel.anchorNode, sel.anchorOffset);
    return range.toString().replace(/\u00a0/g, " ");
  }

  // ---- undo ----

  function snapshot() {
    return { html: snapshotInnerHtml(root), sel: saveSel(), title };
  }

  function record(kind) {
    const now = Date.now();
    const last = undoStack[undoStack.length - 1];
    if (last && last.kind === kind && (kind === "type" || kind === "delete") && now - last.at < COALESCE_MS) {
      last.at = now;
      return;
    }
    undoStack.push({ ...snapshot(), kind, at: now });
    let bytes = undoStack.reduce((n, e) => n + e.html.length * 2, 0);
    while (undoStack.length > UNDO_MAX || (bytes > UNDO_MAX_BYTES && undoStack.length > 1)) bytes -= undoStack.shift().html.length * 2;
    redoStack = [];
    canUndo = true;
    canRedo = false;
  }

  function apply(entry) {
    root.innerHTML = entry.html;
    title = entry.title;
    root.focus();
    restoreSel(entry.sel);
    loadImages();
    decorate();
    decorateTables();
    refreshState();
  }

  function undo() {
    if (readOnly) return;
    const entry = undoStack.pop();
    if (!entry) return;
    redoStack.push(snapshot());
    apply(entry);
    canUndo = undoStack.length > 0;
    canRedo = true;
    changed("Deshacer");
  }

  function redo() {
    if (readOnly) return;
    const entry = redoStack.pop();
    if (!entry) return;
    undoStack.push({ ...snapshot(), kind: "redo", at: 0 });
    apply(entry);
    canUndo = true;
    canRedo = redoStack.length > 0;
    changed("Rehacer");
  }

  // ---- block operations ----

  function optionsOf(el) {
    return { level: Number(el.tagName.slice(1)) || 1, indent: Number(el.dataset.indent) || 0, checked: el.dataset.checked === "true" };
  }

  function convert(el, type, opts = {}) {
    const next = blockElement(document, type, opts);
    if (el.dataset.id) next.dataset.id = el.dataset.id;
    if (el.dataset.extra) next.dataset.extra = el.dataset.extra;
    if (type === "codeblock") next.textContent = runsOf(el).map((r) => r.text ?? "").join("");
    else if (el.tagName === "PRE") appendRuns(next, [{ type: "text", text: el.textContent }], token);
    else next.append(...el.childNodes);
    ensureCaretSlot(next);
    el.replaceWith(next);
    return next;
  }

  function setBlockType(type, level = 1, toggle = false) {
    const blocks = selectedBlocks().filter((b) => b.tagName !== "HR" && b.tagName !== "TABLE");
    if (!blocks.length) return;
    const saved = saveSel();
    record("format");
    const allSame = blocks.every((b) => blockTypeOf(b) === type && (type !== "heading" || Number(b.tagName[1]) === level));
    const target = toggle && allSame ? "paragraph" : type;
    for (const b of blocks) convert(b, target, { level, indent: target === blockTypeOf(b) ? 0 : Number(b.dataset.indent) || 0 });
    restoreSel(saved);
    refreshState();
    changed("Formato");
  }

  function indent(delta) {
    const blocks = selectedBlocks().filter((b) => LIST_TYPES.includes(blockTypeOf(b)));
    if (!blocks.length) return false;
    record("indent");
    for (const b of blocks) {
      const next = Math.max(0, Math.min(4, (Number(b.dataset.indent) || 0) + delta));
      if (next) b.dataset.indent = String(next);
      else delete b.dataset.indent;
    }
    changed("Sangría");
    return true;
  }

  async function insertBlockAfter(after, el, { skipConfirm = false } = {}) {
    if (!skipConfirm) {
      const before = root.children.length;
      const warnings = thresholdWarnings({ blocks: before }, { blocks: before + 1 });
      if (warnings.length && !(await confirmThresholds(warnings))) return null;
    }
    if (after) after.after(el);
    else root.append(el);
    return el;
  }

  function ensureParagraphAfter(el) {
    if (el.nextElementSibling) return el.nextElementSibling;
    const p = blockElement(document, "paragraph");
    ensureCaretSlot(p);
    el.after(p);
    return p;
  }

  async function enter(e) {
    const block = caretBlock();
    if (!block) return;
    const sel = selection();
    const cell = sel.anchorNode.parentElement?.closest?.("td");
    if (e.shiftKey || cell) {
      record("enter");
      document.execCommand("insertLineBreak");
      changed("Salto");
      return;
    }
    const type = blockTypeOf(block);
    const emptyList = isEmptyBlock(block) && (LIST_TYPES.includes(type) || type === "quote" || type === "heading");
    let addsBlock = false;
    if (type === "codeblock") {
      const atEnd = offsetIn(block, sel.anchorNode, sel.anchorOffset) >= unitsOf(block);
      addsBlock = atEnd && block.textContent.endsWith("\n");
    } else if (!emptyList) {
      addsBlock = true;
    }
    if (addsBlock) {
      const before = root.children.length;
      const warnings = thresholdWarnings({ blocks: before }, { blocks: before + 1 });
      if (warnings.length && !(await confirmThresholds(warnings))) return;
    }
    const activeSel = selection() ?? sel;
    record("enter");
    if (!activeSel.isCollapsed) activeSel.getRangeAt(0).deleteContents();
    if (type === "codeblock") {
      const live = selection() ?? activeSel;
      const text = block.textContent;
      const atEnd = offsetIn(block, live.anchorNode, live.anchorOffset) >= unitsOf(block);
      if (atEnd && text.endsWith("\n")) {
        block.textContent = text.replace(/\n$/, "");
        ensureCaretSlot(block);
        const p = await insertBlockAfter(block, blockElement(document, "paragraph"), { skipConfirm: true });
        if (p) { ensureCaretSlot(p); placeCaret(p, 0); }
      } else {
        document.execCommand("insertText", false, "\n");
      }
      changed("Salto");
      return;
    }
    if (emptyList) {
      if (LIST_TYPES.includes(type) && Number(block.dataset.indent)) indent(-1);
      else placeCaret(convert(block, "paragraph"), 0);
      changed("Formato");
      return;
    }
    const live = selection() ?? activeSel;
    const range = live.getRangeAt(0);
    const tail = document.createRange();
    tail.setStart(range.startContainer, range.startOffset);
    tail.setEnd(block, block.childNodes.length);
    const atEnd = !tail.toString().length && !tail.cloneContents().querySelector?.(".nchip, img");
    const nextType = LIST_TYPES.includes(type) || (type === "heading" && !atEnd) || type === "quote" ? type : "paragraph";
    const el = blockElement(document, nextType, { ...optionsOf(block), checked: false });
    if (!(await insertBlockAfter(block, el, { skipConfirm: true }))) return;
    el.append(tail.extractContents());
    for (const node of [block, el]) {
      if (isEmptyBlock(node)) node.replaceChildren();
      ensureCaretSlot(node);
    }
    placeCaret(el, 0);
    changed("Párrafo");
  }

  function deleteRangeWithChip(e, block, sel) {
    const range = sel.getRangeAt(0);
    if (topOf(range.startContainer) !== block || topOf(range.endContainer) !== block) return false;
    if (!range.cloneContents().querySelector?.(".nchip")) return false;
    e.preventDefault();
    record("delete");
    range.deleteContents();
    ensureCaretSlot(block);
    changed("Borrar");
    return true;
  }

  function deleteAdjacentChip(e, block, sel, dir) {
    const chip = adjacentChip(block, sel.anchorNode, sel.anchorOffset, dir);
    if (!chip) return false;
    e.preventDefault();
    record("delete");
    const caret = removeChipNode(chip, block);
    placeCaret(caret.node, caret.offset);
    changed("Borrar");
    return true;
  }

  function backspace(e) {
    const block = caretBlock();
    const sel = selection();
    if (!block || !sel) return;
    if (!sel.isCollapsed) { deleteRangeWithChip(e, block, sel); return; }
    const text = sel.anchorNode.nodeType === 3 ? sel.anchorNode.data : "";
    if (text && isEmptyAutoPair(text, sel.anchorOffset)) {
      e.preventDefault();
      record("delete");
      sel.anchorNode.deleteData(sel.anchorOffset - 1, 2);
      changed("Borrar");
      return;
    }
    if (deleteAdjacentChip(e, block, sel, -1)) return;
    if (!atBlockStart(block)) return;
    const type = blockTypeOf(block);
    if (type !== "paragraph" && type !== "table") {
      e.preventDefault();
      record("format");
      if (LIST_TYPES.includes(type) && Number(block.dataset.indent)) indent(-1);
      else placeCaret(convert(block, "paragraph"), 0);
      changed("Formato");
      return;
    }
    const prev = block.previousElementSibling;
    if (prev?.tagName === "HR" || prev?.tagName === "TABLE" || (isPaste(prev) && prev.dataset.open !== "true")) {
      e.preventDefault();
      record("delete");
      if (prev.tagName !== "TABLE") prev.remove();
      else if (isEmptyBlock(block)) { block.remove(); placeCaret(prev.querySelector("td:last-child") ?? prev, 0); }
      changed("Borrar");
    }
  }

  function forwardDelete(e) {
    const block = caretBlock();
    const sel = selection();
    if (!block || !sel) return;
    if (!sel.isCollapsed) { deleteRangeWithChip(e, block, sel); return; }
    deleteAdjacentChip(e, block, sel, 1);
  }

  function tab(e) {
    const block = caretBlock();
    if (!block) return;
    e.preventDefault();
    const sel = selection();
    const cell = sel.anchorNode.parentElement?.closest?.("td") ?? (sel.anchorNode.nodeName === "TD" ? sel.anchorNode : null);
    if (cell) {
      const cells = [...block.querySelectorAll("td")];
      const next = cells[cells.indexOf(cell) + (e.shiftKey ? -1 : 1)];
      if (next) placeCaret(next, 0);
      return;
    }
    if (indent(e.shiftKey ? -1 : 1)) return;
    if (blockTypeOf(block) === "codeblock") {
      record("type");
      if (!e.shiftKey) document.execCommand("insertText", false, "  ");
      else {
        const node = sel.anchorNode;
        if (node.nodeType === 3) {
          const lineStart = node.data.lastIndexOf("\n", sel.anchorOffset - 1) + 1;
          const spaces = /^ {1,2}/.exec(node.data.slice(lineStart))?.[0].length ?? 0;
          if (spaces) { node.deleteData(lineStart, spaces); placeCaret(node, Math.max(lineStart, sel.anchorOffset - spaces)); }
        }
      }
      changed("Sangría");
      return;
    }
    record("type");
    document.execCommand("insertText", false, "  ");
    changed("Escribir");
  }

  // ---- inline formatting ----

  function toggleMark(mark) {
    if (!selection()) root.focus();
    record("format");
    if (mark === "code") toggleCode();
    else document.execCommand(MARK_COMMANDS[mark]);
    refreshState();
    changed("Formato");
  }

  function unwrap(el) {
    el.replaceWith(...el.childNodes);
  }

  function toggleCode() {
    const sel = selection();
    if (!sel) return;
    const range = sel.getRangeAt(0);
    const inside = sel.anchorNode.parentElement?.closest("code");
    if (inside && root.contains(inside)) {
      unwrap(inside);
      return;
    }
    const code = document.createElement("code");
    if (range.collapsed) {
      code.textContent = "​";
      range.insertNode(code);
      placeCaret(code.firstChild, 1);
      return;
    }
    const frag = range.extractContents();
    frag.querySelectorAll("code").forEach(unwrap);
    code.append(frag);
    range.insertNode(code);
    const sel2 = getSelection();
    sel2.removeAllRanges();
    const r = document.createRange();
    r.selectNodeContents(code);
    sel2.addRange(r);
  }

  function clearFormatting() {
    if (!selection()) return;
    record("format");
    document.execCommand("removeFormat");
    document.execCommand("unlink");
    const range = selection().getRangeAt(0);
    for (const code of [...root.querySelectorAll("code")]) if (range.intersectsNode(code)) unwrap(code);
    refreshState();
    changed("Formato");
  }

  function openLinkBar() {
    const sel = selection();
    if (!sel) return;
    savedRange = sel.getRangeAt(0).cloneRange();
    const anchor = sel.anchorNode.parentElement?.closest("a");
    linkBar = { url: anchor?.getAttribute("href") ?? "https://", editing: Boolean(anchor) };
  }

  function applyLink() {
    const url = linkBar?.url.trim();
    linkBar = null;
    if (!savedRange) return;
    root.focus();
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(savedRange);
    if (!url || url === "https://") return;
    record("format");
    const anchor = savedRange.startContainer.parentElement?.closest("a");
    if (anchor && root.contains(anchor)) anchor.setAttribute("href", url);
    else if (savedRange.collapsed) {
      const a = document.createElement("a");
      a.href = url;
      a.textContent = url;
      savedRange.insertNode(a);
      placeCaret(a.parentNode, [...a.parentNode.childNodes].indexOf(a) + 1);
    } else document.execCommand("createLink", false, url);
    changed("Link");
  }

  function removeLink() {
    linkBar = null;
    if (!savedRange) return;
    const anchor = savedRange.startContainer.parentElement?.closest("a");
    if (!anchor || !root.contains(anchor)) return;
    record("format");
    unwrap(anchor);
    changed("Link");
  }

  // ---- tables, dividers ----

  async function insertAfterCaret(el, { skipConfirm = false } = {}) {
    const block = caretBlock() ?? root.lastElementChild;
    if (!(await insertBlockAfter(block, el, { skipConfirm }))) return false;
    const next = ensureParagraphAfter(el);
    if (block && isEmptyBlock(block) && blockTypeOf(block) === "paragraph") block.remove();
    placeCaret(el.tagName === "TABLE" ? el.querySelector("td") : next, 0);
    return true;
  }

  async function confirmBlockAddition() {
    const before = root.children.length;
    const warnings = thresholdWarnings({ blocks: before }, { blocks: before + 1 });
    if (warnings.length && !(await confirmThresholds(warnings))) return false;
    return true;
  }

  async function insertTable() {
    if (!(await confirmBlockAddition())) return;
    record("table");
    await insertAfterCaret(renderBlock(document, createTableBlock(3, 3), token), { skipConfirm: true });
    decorateTables();
    changed("Tabla");
  }

  async function insertDivider() {
    if (!(await confirmBlockAddition())) return;
    record("divider");
    await insertAfterCaret(blockElement(document, "divider"), { skipConfirm: true });
    changed("Divisor");
  }

  function currentCell() {
    const sel = selection();
    const node = sel?.anchorNode;
    return (node?.nodeType === 1 ? node : node?.parentElement)?.closest("td") ?? null;
  }

  async function tableOp(op) {
    if (readOnly) return;
    const cell = currentCell();
    if (!cell) return;
    const row = cell.parentElement;
    const table = cell.closest("table");
    const rows = [...table.querySelectorAll("tr")];
    const col = [...row.children].indexOf(cell);
    const emptyCell = () => { const td = document.createElement("td"); td.append(document.createElement("br")); return td; };
    if (op === "addRow") {
      const warnings = thresholdWarnings({ tableRows: rows.length }, { tableRows: rows.length + 1 });
      if (warnings.length && !(await confirmThresholds(warnings))) return;
    } else if (op === "addCol") {
      const warnings = thresholdWarnings({ tableCols: row.children.length }, { tableCols: row.children.length + 1 });
      if (warnings.length && !(await confirmThresholds(warnings))) return;
    }
    record("table");
    const widths = readTableWidths(table);
    if (op === "addRow") {
      const tr = document.createElement("tr");
      for (let i = 0; i < row.children.length; i++) tr.append(emptyCell());
      row.after(tr);
      placeCaret(tr.firstChild, 0);
    } else if (op === "addCol") {
      for (const r of rows) r.children[col].after(emptyCell());
      if (widths) {
        widths.splice(col + 1, 0, null);
        writeTableWidths(table, widths);
      }
      placeCaret(row.children[col + 1], 0);
    } else if (op === "delRow" && rows.length > 2) {
      const target = row.nextElementSibling ?? row.previousElementSibling;
      row.remove();
      placeCaret(target.children[Math.min(col, target.children.length - 1)], 0);
    } else if (op === "delCol" && row.children.length > 1) {
      for (const r of rows) r.children[col]?.remove();
      if (widths) {
        widths.splice(col, 1);
        writeTableWidths(table, widths);
      }
      placeCaret(row.children[Math.max(0, col - 1)], 0);
    } else if (op === "remove") {
      const p = blockElement(document, "paragraph");
      ensureCaretSlot(p);
      table.replaceWith(p);
      placeCaret(p, 0);
    }
    if (op !== "remove") decorateTables();
    refreshState();
    changed("Tabla");
  }

  function toggleTableWrap() {
    if (readOnly) return;
    const table = currentCell()?.closest("table");
    if (!table) return;
    const next = table.dataset.cellWrap === "truncate" ? "wrap" : "truncate";
    record("table");
    table.dataset.cellWrap = next;
    if (next === "truncate" && !hasFixedWidths(readTableWidths(table))) {
      applyTableColumnWidths(table, fittedTruncateWidths(table));
    } else if (next === "wrap") {
      applyTableColumnWidths(table, readTableWidths(table) ?? []);
    }
    applyTableCellWrap(table, next);
    tableWrap = next;
    changed("Tabla");
  }

  function tableInfoFromHandle(handle) {
    const table = handle?.closest?.("table");
    const col = Number(handle?.dataset.col);
    if (!table || !Number.isInteger(col) || col < 0) return null;
    return { table, col };
  }

  function startTableColumnDrag(e) {
    if (readOnly || e.button !== 0) return false;
    const handle = e.target?.closest?.(".col-resize");
    const info = tableInfoFromHandle(handle);
    if (!info) return false;
    if (stopColDrag) {
      stopColDrag();
      stopColDrag = null;
    }
    e.preventDefault();
    e.stopPropagation();
    if (lastTableCursor?.cell?.isConnected && lastTableCursor.cell.closest("table") === info.table) columnResizeReturn = lastTableCursor;
    handle?.focus?.({ preventScroll: true });
    const startX = e.clientX;
    const startWidths = materializeColumnWidths(readTableWidths(info.table), measureColumnWidths(info.table));
    let recorded = false;
    const move = (ev) => {
      const dx = ev.clientX - startX;
      if (!recorded && dx === 0) return;
      if (!recorded) {
        record("table");
        recorded = true;
      }
      const next = resizeColumn(startWidths, info.col, dx);
      writeTableWidths(info.table, next);
      applyTableColumnWidths(info.table, next);
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      stopColDrag = null;
      if (!recorded) return;
      refreshState();
      changed("Tabla");
    };
    stopColDrag = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    return true;
  }

  function resetTableColumn(table, col) {
    if (readOnly) return;
    const widths = readTableWidths(table);
    if (!widths || !hasFixedWidths(widths) || widths[col] == null) return;
    record("table");
    const next = resetColumn(widths, col);
    writeTableWidths(table, next);
    applyTableColumnWidths(table, next);
    refreshState();
    changed("Tabla");
  }

  function stepTableColumn(table, col, delta) {
    if (readOnly) return;
    const base = materializeColumnWidths(readTableWidths(table), measureColumnWidths(table));
    record("table");
    const next = resizeColumn(base, col, delta);
    writeTableWidths(table, next);
    applyTableColumnWidths(table, next);
    refreshState();
    changed("Tabla");
  }

  function restoreColumnFocus(fallbackCell = null) {
    const ret = columnResizeReturn;
    columnResizeReturn = null;
    const cell = ret?.cell?.isConnected ? ret.cell : fallbackCell?.isConnected ? fallbackCell : null;
    root?.focus({ preventScroll: true });
    if (ret?.saved) restoreSel(ret.saved);
    else if (cell) placeCaret(cell, 0);
    return true;
  }

  function focusResizeHandle(handle) {
    const clear = () => {
      handle.classList.remove("kbd-focus");
      handle.removeEventListener("blur", clear);
    };
    handle.classList.add("kbd-focus");
    handle.addEventListener("blur", clear, { once: true });
    handle.focus({ preventScroll: true });
  }

  function firstVisibleNoteTable() {
    if (!root) return null;
    const host = root.closest(".scroll") ?? root.parentElement;
    const bounds = host?.getBoundingClientRect?.();
    const hasBounds = bounds && bounds.width > 0 && bounds.height > 0;
    for (const table of root.querySelectorAll("table")) {
      const rect = table.getBoundingClientRect?.();
      if (!rect || rect.width <= 0 || rect.height <= 0) continue;
      if (hasBounds && !(rect.bottom > bounds.top && rect.top < bounds.bottom && rect.right > bounds.left && rect.left < bounds.right)) continue;
      return table;
    }
    return null;
  }

  function handleTableResizeKey(e) {
    const info = tableInfoFromHandle(e.target?.closest?.(".col-resize"));
    if (!info) return false;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      return restoreColumnFocus(e.target?.closest?.(".col-resize")?.closest("th, td") ?? null);
    }
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      e.preventDefault();
      e.stopPropagation();
      const step = e.shiftKey ? COLUMN_STEP_LARGE : COLUMN_STEP;
      stepTableColumn(info.table, info.col, e.key === "ArrowRight" ? step : -step);
      return true;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      resetTableColumn(info.table, info.col);
      return true;
    }
    return false;
  }

  export function focusColumnResize() {
    if (readOnly) return false;
    const liveSel = selection();
    let cell = currentCell();
    let saved = null;
    if (cell?.closest("table")) saved = saveSel();
    else cell = null;
    if (!cell && !liveSel && lastTableCursor?.cell?.isConnected) {
      cell = lastTableCursor.cell;
      saved = lastTableCursor.saved;
    }
    if (!cell) {
      const table = firstVisibleNoteTable();
      let handle = table?.querySelector(".col-resize") ?? null;
      if (!handle && table) {
        ensureColumnHandles(table, { label: t("Redimensionar columna") });
        handle = table.querySelector(".col-resize");
      }
      if (!handle) {
        onNotice?.(t("No hay tablas visibles"));
        return false;
      }
      columnResizeReturn = { cell: handle.closest("th, td"), saved: null };
      focusResizeHandle(handle);
      return true;
    }
    const table = cell.closest("table");
    const col = columnIndexOfCell(cell);
    if (!table || col < 0) return false;
    let handle = handleForColumn(table, col);
    if (!handle) {
      ensureColumnHandles(table, { label: t("Redimensionar columna") });
      handle = handleForColumn(table, col);
    }
    if (!handle) return false;
    columnResizeReturn = { cell, saved };
    focusResizeHandle(handle);
    return true;
  }

  function onTableDoubleClick(e) {
    const info = tableInfoFromHandle(e.target?.closest?.(".col-resize"));
    if (!info) return;
    e.preventDefault();
    e.stopPropagation();
    resetTableColumn(info.table, info.col);
  }

  // ---- chips ----

  $effect(() => {
    const img = chipBar?.img;
    if (!img) return;
    img.classList.add("selected");
    return () => img.classList.remove("selected");
  });

  function selectChip(img) {
    root?.focus({ preventScroll: true });
    const range = document.createRange();
    range.selectNode(img);
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
    chipBar = { img, caption: img.dataset.caption ?? "" };
  }

  function commitCaption() {
    if (!chipBar || readOnly) return;
    const { img, caption } = chipBar;
    if ((img.dataset.caption ?? "") === caption.trim()) return;
    record("caption");
    img.dataset.caption = caption.trim();
    img.title = caption.trim() || img.dataset.asset;
    img.alt = img.title || "imagen";
    changed("Pie de imagen");
  }

  function removeChip() {
    if (!chipBar || readOnly) return;
    const img = chipBar.img;
    const block = topOf(img);
    record("image");
    chipBar = null;
    if (block) {
      const caret = removeChipNode(img, block);
      placeCaret(caret.node, caret.offset);
    } else {
      img.remove();
    }
    changed("Quitar imagen");
  }

  let player = $state(null);

  /** Images open in capy's viewer; video and audio play in an overlay inside the note. */
  async function openChip(img) {
    const media = img.dataset.media;
    if (!media) return onOpenPath(`${stageDir}/assets/${img.dataset.staged}`);
    const { url } = await urlFor(img.dataset.staged).catch(() => ({ url: null }));
    if (!url) return onNotice(t("No se pudo leer el adjunto"));
    const all = [...root.querySelectorAll(".nchip")];
    player = { media, url, n: all.indexOf(img) + 1, name: img.dataset.caption || img.dataset.asset || img.dataset.staged };
  }

  function closePlayer() {
    player = null;
    root?.focus();
  }

  const chipInfo = (el, i) => ({ el, n: i + 1, media: el.dataset.media || "image", name: el.dataset.asset || el.dataset.staged, caption: el.dataset.caption || "", size: Number(el.dataset.size) || 0, staged: el.dataset.staged });
  const MEDIA_LABEL = { image: t("Imagen"), video: t("Video"), audio: t("Audio") };
  const fmtSize = (b) => (b >= 1048576 ? `${(b / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1024))} KB`);

  async function showPreview(el) {
    const all = [...root.querySelectorAll(".nchip")];
    const info = chipInfo(el, all.indexOf(el));
    const rect = el.getBoundingClientRect();
    const { url } = await urlFor(info.staged).catch(() => ({ url: null }));
    if (!url || !el.matches(":hover")) return;
    const width = info.media === "audio" ? 300 : 420;
    const left = Math.max(8, Math.min(window.innerWidth - width - 8, rect.left));
    const below = window.innerHeight - rect.bottom > 320;
    preview = { ...info, url, left, top: below ? rect.bottom + 6 : null, bottom: below ? null : window.innerHeight - rect.top + 6 };
  }

  function onMouseOver(e) {
    handleTableTooltipHover(e);
    if (bigImages) return;
    const el = e.target.closest?.(".nchip");
    if (el && el !== preview?.el) showPreview(el);
  }

  function onMouseOut(e) {
    handleTableTooltipHover(e);
    const el = e.target.closest?.(".nchip");
    if (el && !el.contains(e.relatedTarget)) preview = null;
  }

  function toggleAttachments() {
    showHistory = false;
    showExport = false;
    showAttachments = !showAttachments;
    if (!showAttachments) return;
    const pastes = [...root.querySelectorAll("pre[data-extra]")].filter(isPaste);
    attachments = [...[...root.querySelectorAll(".nchip")].map(chipInfo), ...pastes.map((el, i) => ({ el, n: i + 1, paste: true, name: el.textContent.split("\n")[0].slice(0, 80), caption: "", lines: Number(el.dataset.lines) || 0 }))];
  }

  function revealChip(item) {
    showAttachments = false;
    item.el.scrollIntoView({ block: "center" });
    root.focus();
    if (item.paste) { if (item.el.dataset.open !== "true") togglePaste(item.el); }
    else selectChip(item.el);
    item.el.classList.add("flash");
    setTimeout(() => item.el.classList.remove("flash"), 900);
  }

  // ---- paste and drop ----

  function insertFragment(frag) {
    let sel = selection();
    if (!sel) {
      const last = root.lastElementChild;
      placeCaret(last, last.childNodes.length);
      sel = getSelection();
    }
    const range = sel.getRangeAt(0);
    range.deleteContents();
    const block = topOf(range.startContainer);
    if (block && (block.tagName === "HR")) placeCaret(ensureParagraphAfter(block), 0);
    const r = getSelection().getRangeAt(0);
    const firstNode = frag.firstChild;
    const lastNode = frag.lastChild;
    r.insertNode(frag);
    if (!lastNode) return;
    if (isChipNode(firstNode)) {
      const prev = firstNode.previousSibling;
      if (!prev || isChipNode(prev)) firstNode.parentNode.insertBefore(document.createTextNode("\u200b"), firstNode);
    }
    if (isChipNode(lastNode)) {
      // WebKit cannot rest the caret right after a non-editable atom; a zero-width slot can (runsOf drops it).
      const next = lastNode.nextSibling;
      const slot = next?.nodeType === 3 ? next : lastNode.parentNode.insertBefore(document.createTextNode("\u200b"), next);
      if (!slot.data.startsWith("\u200b")) slot.insertData(0, "\u200b");
      placeCaret(slot, 1);
      return;
    }
    placeCaret(lastNode.parentNode, [...lastNode.parentNode.childNodes].indexOf(lastNode) + 1);
  }

  async function insertBlocks(blocks, { skipConfirm = false } = {}) {
    if (!blocks.length) return false;
    const textual = (b) => !["table", "divider", "codeblock"].includes(b.type);
    if (blocks.length === 1 && textual(blocks[0])) {
      const frag = document.createDocumentFragment();
      appendRuns(frag, blocks[0].children, token);
      insertFragment(frag);
      return true;
    }
    if (!skipConfirm) {
      const before = root.children.length;
      const warnings = thresholdWarnings({ blocks: before }, { blocks: before + blocks.length });
      if (warnings.length && !(await confirmThresholds(warnings))) return false;
    }
    const block = caretBlock() ?? root.lastElementChild;
    const sel = selection();
    if (sel && !sel.isCollapsed) sel.getRangeAt(0).deleteContents();
    let after = block;
    if (block && block.tagName !== "TABLE" && block.tagName !== "HR" && selection()) {
      const range = getSelection().getRangeAt(0);
      const tail = document.createRange();
      tail.setStart(range.startContainer, range.startOffset);
      tail.setEnd(block, block.childNodes.length);
      const rest = tail.extractContents();
      const tailEl = blockElement(document, blockTypeOf(block) === "heading" ? "paragraph" : blockTypeOf(block), optionsOf(block));
      tailEl.append(rest);
      if (!isEmptyBlock(tailEl)) block.after(tailEl);
      if (isEmptyBlock(block)) { after = block.previousElementSibling; block.remove(); }
    }
    let last = null;
    for (const b of blocks) {
      const el = renderBlock(document, { ...b, id: b.id }, token);
      delete el.dataset.id;
      if (!(await insertBlockAfter(after, el, { skipConfirm: true }))) break;
      if (!after) root.prepend(el);
      after = el;
      last = el;
    }
    if (last) placeCaret(last, last.childNodes.length && last.lastChild.nodeName === "BR" ? last.childNodes.length - 1 : last.childNodes.length);
    return last !== null;
  }

  /** WebKitGTK often hides clipboard images from the paste event; read them through the plugin. */
  async function pasteClipboardImage() {
    let image;
    try { image = await readImage(); } catch { return false; }
    const [{ width, height }, rgba] = await Promise.all([image.size(), image.rgba()]);
    image.close?.();
    if (!width || !height) return false;
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(rgba), width, height), 0, 0);
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/png"));
    if (!blob) return false;
    const warnings = stagedFileWarnings([{ name: "clipboard.png", bytes: blob.size }]);
    if (!(await confirmThresholds(warnings))) return true;
    try { await insertImages([await stageBlob(blob, "clipboard.png")], { skipConfirm: true }); } catch (err) { onNotice(String(err)); }
    return true;
  }

  let pasteSeen = false;
  let allowNextInput = false;

  function onPasteKey() {
    pasteSeen = false;
    setTimeout(() => { if (!pasteSeen) pasteClipboardImage(); }, 150);
  }

  async function onPaste(e) {
    if (readOnly) return;
    pasteSeen = true;
    e.preventDefault();
    const data = e.clipboardData;
    const isMedia = (type) => /^(image|video|audio)\//.test(type);
    const fromItems = [...(data?.items ?? [])].filter((i) => i.kind === "file" && isMedia(i.type)).map((i) => i.getAsFile()).filter(Boolean);
    const files = fromItems.length ? fromItems : [...(data?.files ?? [])].filter((f) => isMedia(f.type));
    if (files.length) {
      const warnings = stagedFileWarnings(files.map((f) => ({ name: f.name || "clipboard.png", bytes: f.size })));
      if (!(await confirmThresholds(warnings))) return;
      const staged = [];
      for (const f of files) {
        try { staged.push(await stageBlob(f, f.name)); } catch (err) { onNotice(String(err)); }
      }
      await insertImages(staged, { skipConfirm: true });
      return;
    }
    const html = data?.getData("text/html") ?? "";
    const plain = data?.getData("text/plain") ?? "";
    if (!html && !plain) {
      if (!(await pasteClipboardImage())) onNotice(t("El portapapeles no tiene texto ni una imagen que se pueda pegar"));
      return;
    }
    const beforeChars = totalTextChars();
    const charWarnings = thresholdWarnings({ chars: beforeChars }, { chars: beforeChars + plain.length });
    const lines = plain.split("\n").length;
    let pendingBlocks = null;
    let collapsedPaste = false;
    if (!inCode() && (lines >= PASTE_COLLAPSE_LINES || plain.length >= PASTE_COLLAPSE_CHARS)) {
      collapsedPaste = true;
      pendingBlocks = [{ id: makeBlockId(), type: "codeblock", extra: { paste: true }, children: [{ type: "text", text: plain.replace(/\n+$/, "") }] }];
    } else if (inCode()) {
      // plain text goes straight into the current code block
    } else if (html && !html.includes("<pre")) {
      const holder = document.createElement("div");
      holder.innerHTML = new DOMParser().parseFromString(html, "text/html").body.innerHTML;
      pendingBlocks = blocksFromDom(holder, { token, foreign: true });
    } else if (plain.includes("\n")) {
      pendingBlocks = parseMarkdownToBlocks(plain, null);
    }
    if (pendingBlocks && !pendingBlocks.length) pendingBlocks = null;
    const textual = (b) => !["table", "divider", "codeblock"].includes(b.type);
    const blockWarnings = pendingBlocks && !(pendingBlocks.length === 1 && textual(pendingBlocks[0]))
      ? thresholdWarnings({ blocks: root.children.length }, { blocks: root.children.length + pendingBlocks.length })
      : [];
    const warnings = [...charWarnings, ...blockWarnings];
    const needsConfirm = warnings.length > 0;
    const confirmed = needsConfirm ? await confirmThresholds(warnings) : true;
    const steps = planPaste({ needsConfirm, confirmed });
    if (!steps.includes("record")) return;
    record("paste");
    if (pendingBlocks) {
      if (!(await insertBlocks(pendingBlocks, { skipConfirm: true }))) return;
      if (collapsedPaste) {
        decorate();
        const folded = topOf(getSelection().anchorNode);
        if (folded && isPaste(folded)) placeCaret(ensureParagraphAfter(folded), 0);
      }
    } else {
      document.execCommand("insertText", false, plain);
    }
    loadImages();
    changed("Pegar");
  }

  const codeOf = (node) => (node?.nodeType === 1 ? node : node?.parentElement)?.closest("pre, code") ?? null;

  /** Copying from the note puts the selection on the clipboard as the "Copiar markdown" export. */
  function onCopy(e) {
    const sel = selection();
    if (!sel || sel.isCollapsed || !e.clipboardData) return;
    const code = codeOf(sel.anchorNode);
    if (code && code === codeOf(sel.focusNode)) return;
    const holder = document.createElement("div");
    holder.append(sel.getRangeAt(0).cloneContents());
    clearResizeFocus(holder);
    for (const cell of holder.querySelectorAll("th, td")) cell.removeAttribute("title");
    const doc = { title: title.trim() || fileStem || "Untitled Note", blocks: blocksFromDom(holder, { token }) };
    const markdown = serializeToMarkdown(doc).trimEnd();
    if (!markdown) return;
    e.preventDefault();
    e.clipboardData.setData("text/plain", markdown);
    e.clipboardData.setData("text/html", holder.innerHTML);
    if (!listImageChips(doc.blocks).length) return;
    exportDoc(doc)
      .then((out) => writeText(out.markdown.trimEnd()))
      .then(() => onNotice(t("Markdown copiado")))
      .catch((err) => onNotice(t("exportar: {error}", { error: err })));
  }

  async function pastePlain() {
    const text = await readText().catch(() => "");
    if (!text) return;
    const beforeChars = totalTextChars();
    const warnings = thresholdWarnings({ chars: beforeChars }, { chars: beforeChars + text.length });
    if (warnings.length && !(await confirmThresholds(warnings))) return;
    record("paste");
    document.execCommand("insertText", false, text);
    changed("Pegar");
  }

  const inCode = () => {
    const sel = selection();
    const el = sel?.anchorNode?.nodeType === 1 ? sel.anchorNode : sel?.anchorNode?.parentElement;
    return Boolean(el?.closest("pre, code"));
  };

  function onDrop(e) {
    if (readOnly) return;
    const internal = e.dataTransfer?.getData("text/x-capy-path");
    if (!internal) return;
    e.preventDefault();
    const range = document.caretRangeFromPoint?.(e.clientX, e.clientY);
    if (range && root.contains(range.startContainer)) placeCaret(range.startContainer, range.startOffset);
    stagePaths(internal.split("\n").filter(Boolean));
  }

  // ---- input pipeline ----

  function onBeforeInput(e) {
    const kind = e.inputType;
    if (kind === "historyUndo") { e.preventDefault(); undo(); return; }
    if (kind === "historyRedo") { e.preventDefault(); redo(); return; }
    if (kind === "insertParagraph") { e.preventDefault(); return; }
    if (kind === "insertText" && e.data && !allowNextInput) {
      const beforeChars = totalTextChars();
      const nextChars = beforeChars + e.data.length;
      if (nextChars > MAX_TEXT_CHARS) {
        const warnings = thresholdWarnings({ chars: beforeChars }, { chars: nextChars });
        if (warnings.length) {
          e.preventDefault();
          allowNextInput = true;
          confirmThresholds(warnings).then((ok) => {
            if (ok) document.execCommand("insertText", false, e.data);
            allowNextInput = false;
            refreshState();
          });
          return;
        }
      }
    }
    if (kind === "insertText" && e.data && !inCode()) {
      const sel = selection();
      const node = sel?.anchorNode;
      if (sel?.isCollapsed && node?.nodeType === 3) {
        if (isOvertypeCloser(node.data, sel.anchorOffset, e.data)) {
          e.preventDefault();
          placeCaret(node, sel.anchorOffset + 1);
          return;
        }
        if (AUTO_PAIRS[e.data] && shouldAutoClose(node.data, sel.anchorOffset, e.data)) {
          e.preventDefault();
          record("type");
          const at = sel.anchorOffset;
          node.insertData(at, e.data + AUTO_PAIRS[e.data]);
          placeCaret(node, at + 1);
          changed("Escribir");
          return;
        }
      }
    }
    record(kind.startsWith("delete") ? "delete" : "type");
  }

  function onInput(e) {
    decorate();
    if (e.inputType === "insertText" && e.data) liveMarkdown(e.data);
    if (e.inputType?.startsWith("delete")) cleanStyleSpans();
    changed(e.inputType?.startsWith("delete") ? "Borrar" : "Escribir");
    refreshState();
  }

  /** WebKit keeps the look of merged blocks with styled spans; doc.json has no place for them. */
  function cleanStyleSpans() {
    for (const span of [...root.querySelectorAll("span:not([class]), font")]) unwrap(span);
  }

  const BLOCK_TRIGGERS = [
    [/^(#{1,6}) $/, (m) => ["heading", { level: m[1].length }]],
    [/^[-*] $/, () => ["bullet", {}]],
    [/^1[.)] $/, () => ["numbered", {}]],
    [/^\[ ?\] $/, () => ["check", {}]],
    [/^\[[xX]\] $/, () => ["check", { checked: true }]],
    [/^> $/, () => ["quote", {}]],
  ];

  function liveMarkdown(typed) {
    const block = caretBlock();
    const type = blockTypeOf(block);
    if (!block || (type !== "paragraph" && !LIST_TYPES.includes(type))) return inlineMarkdown(typed);
    const before = textBeforeCaret(block);
    for (const [re, make] of BLOCK_TRIGGERS) {
      const m = re.exec(before);
      if (!m) continue;
      const [nextType, opts] = make(m);
      if (nextType === type && !opts.checked) break;
      stripPrefix(block, before.length);
      placeCaret(convert(block, nextType, { indent: Number(block.dataset.indent) || 0, ...opts }), 0);
      return;
    }
    if (type !== "paragraph") return inlineMarkdown(typed);
    if (before === "```" && typed === "`") {
      stripPrefix(block, 3);
      placeCaret(convert(block, "codeblock"), 0);
    } else if (before === "---" && typed === "-") {
      const hr = blockElement(document, "divider");
      const onlyPrefix = block.textContent.replace(/\u200b/g, "").trim() === "---";
      const beforeCount = root.children.length;
      const warnings = thresholdWarnings({ blocks: beforeCount }, { blocks: beforeCount + (onlyPrefix ? 0 : 1) });
      const run = () => {
        record("divider");
        stripPrefix(block, 3);
        if (isEmptyBlock(block)) { block.replaceWith(hr); } else block.before(hr);
        placeCaret(ensureParagraphAfter(hr), 0);
        changed("Divisor");
      };
      if (!warnings.length) return run();
      confirmThresholds(warnings).then((ok) => { if (ok) run(); });
    } else inlineMarkdown(typed);
  }

  function stripPrefix(block, units) {
    const range = document.createRange();
    range.setStart(block, 0);
    const [node, offset] = pointAt(block, units);
    range.setEnd(node, offset);
    range.deleteContents();
    ensureCaretSlot(block);
  }

  function inlineMarkdown(typed) {
    const sel = selection();
    const node = sel?.anchorNode;
    if (!node || node.nodeType !== 3 || inCode()) return;
    const hit = detectInlineAutoformat(node.data, sel.anchorOffset, typed);
    if (!hit) return;
    const inner = node.data.slice(hit.start + hit.delim, hit.end - hit.delim);
    const range = document.createRange();
    range.setStart(node, hit.start);
    range.setEnd(node, hit.end);
    range.deleteContents();
    const tag = { bold: "strong", italic: "em", strike: "s", code: "code" }[hit.mark];
    const el = document.createElement(tag);
    el.textContent = inner;
    range.insertNode(el);
    const after = document.createTextNode("​");
    el.after(after);
    placeCaret(after, 1);
  }

  function onKeyDown(e) {
    if (readOnly) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") e.preventDefault();
      return;
    }
    if (handleTableResizeKey(e)) return;
    const ctrl = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    const code = e.code;
    const run = (fn) => { e.preventDefault(); e.stopPropagation(); fn(); };
    if (ctrl && !e.altKey && k === "s") return run(save);
    if (ctrl && !e.altKey && !e.shiftKey && k === "z") return run(undo);
    if (ctrl && !e.altKey && (k === "y" || (e.shiftKey && k === "z"))) return run(redo);
    if (ctrl && !e.altKey && e.shiftKey && k === "v") return run(pastePlain);
    if (ctrl && !e.altKey && !e.shiftKey && k === "v") onPasteKey();
    if (ctrl && !e.altKey && !e.shiftKey) {
      if (k === "b") return run(() => toggleMark("bold"));
      if (k === "i") return run(() => toggleMark("italic"));
      if (k === "u") return run(() => toggleMark("underline"));
      if (k === "e") return run(() => toggleMark("code"));
      if (k === "k") return run(openLinkBar);
      if (k === "\\" || code === "Backslash") return run(clearFormatting);
      if (code === "BracketRight") return run(() => indent(1));
      if (code === "BracketLeft") return run(() => indent(-1));
    }
    if (e.altKey && e.shiftKey && !ctrl && code === "Digit5") return run(() => toggleMark("strike"));
    if (ctrl && e.altKey && !e.shiftKey && /^Digit[0-6]$/.test(code)) {
      const level = Number(code.slice(5));
      return run(() => (level ? setBlockType("heading", level) : setBlockType("paragraph")));
    }
    if (ctrl && e.shiftKey && !e.altKey) {
      if (code === "Digit7") return run(() => setBlockType("numbered", 1, true));
      if (code === "Digit8") return run(() => setBlockType("bullet", 1, true));
      if (code === "Digit9") return run(() => setBlockType("check", 1, true));
    }
    if (e.key === "Enter" && !ctrl && !e.altKey) return run(() => enter(e));
    if ((e.key === "Tab" || e.code === "Tab" || e.key === "ISO_Left_Tab") && !ctrl && !e.altKey) return tab(e);
    if ((e.key === "Backspace" || e.key === "Delete") && !ctrl && !e.altKey) {
      if (chipBar?.img?.isConnected) return run(removeChip);
      return e.key === "Backspace" ? backspace(e) : forwardDelete(e);
    }
  }

  function onMouseDown(e) {
    onFocusRequest();
    if (startTableColumnDrag(e)) return;
    const img = e.target.closest?.(".nchip");
    if (img) {
      e.preventDefault();
      if (e.detail >= 2) openChip(img);
      else selectChip(img);
      return;
    }
    chipBar = null;
    const pre = e.target.closest?.("pre");
    if (isPaste(pre) && (pre.dataset.open !== "true" || e.clientY - pre.getBoundingClientRect().top < 28)) {
      e.preventDefault();
      togglePaste(pre);
      return;
    }
    const item = e.target.closest?.('.nlist[data-type="check"]');
    if (!readOnly && item && e.target === item) {
      const rect = item.getBoundingClientRect();
      const pad = parseFloat(getComputedStyle(item).paddingLeft);
      if (e.clientX < rect.left + pad) {
        e.preventDefault();
        record("check");
        if (item.dataset.checked === "true") delete item.dataset.checked;
        else item.dataset.checked = "true";
        changed("Check");
      }
    }
  }

  function onClick(e) {
    const a = e.target.closest?.("a[href]");
    if (a && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      openUrl(a.getAttribute("href")).catch((err) => onNotice(String(err)));
    }
  }

  function refreshState() {
    const sel = selection();
    if (!sel) return;
    const block = topOf(sel.anchorNode);
    const el = sel.anchorNode.nodeType === 1 ? sel.anchorNode : sel.anchorNode.parentElement;
    const cell = currentCell();
    const table = cell?.closest("table");
    tableActive = Boolean(cell);
    if (table) tableWrap = table.dataset.cellWrap === "truncate" ? "truncate" : "wrap";
    active = {
      type: blockTypeOf(block) ?? "paragraph",
      level: block && /^H[1-6]$/.test(block.tagName) ? Number(block.tagName[1]) : 0,
      bold: document.queryCommandState("bold"),
      italic: document.queryCommandState("italic"),
      underline: document.queryCommandState("underline"),
      strike: document.queryCommandState("strikeThrough"),
      code: Boolean(el?.closest("code")),
      link: Boolean(el?.closest("a")),
    };
  }

  // ---- history and export ----

  async function jump(hash) {
    showHistory = false;
    try {
      await flush();
      record("history");
      const contents = await invoke("note_jump", { token, hash });
      const doc = docFromContents(contents);
      if (contents.title) title = contents.title;
      show(doc.blocks);
      checkpointJson = serializeDocJson(currentDoc());
      history = await invoke("note_history", { token });
      historyError = "";
      changed("Historial");
    } catch (e) {
      onNotice(t("historial: {error}", { error: e }));
    }
  }

  function exportDoc(doc) {
    const ordered = computeOrderedAssets(doc.blocks);
    const assets = listImageChips(doc.blocks).map((c) => ({ stagedName: c.image.stagedName, exportName: ordered.get(c.id) }));
    const markdown = serializeToMarkdown(doc, { imagePathPrefix: "{{ASSETS}}/" });
    return invoke("note_export_prompt", { token, slug: slugifyTitle(doc.title), markdown, assets, host: remoteHost });
  }

  async function exportPrompt(action) {
    showExport = false;
    try {
      const out = await exportDoc(currentDoc());
      if (action === "path") { await writeText(out.mdPath); onNotice(t("Ruta copiada: {path}", { path: out.mdPath })); }
      else if (action === "markdown") { await writeText(out.markdown); onNotice(t("Markdown copiado")); }
      else onSendToAgent?.(out.markdown);
    } catch (e) {
      onNotice(t("exportar: {error}", { error: e }));
    }
  }

  const fmtTime = (ms) => new Date(ms).toLocaleString("es", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false });

  function syncFmtArrows() {
    if (!fmtEl) return;
    fmtCanLeft = fmtEl.scrollLeft > 1;
    fmtCanRight = fmtEl.scrollLeft + fmtEl.clientWidth < fmtEl.scrollWidth - 1;
  }

  function scrollFmt(dir) {
    if (!fmtEl) return;
    const step = Math.max(120, Math.round(fmtEl.clientWidth * 0.65));
    fmtEl.scrollBy({ left: dir * step, behavior: "smooth" });
  }

  $effect(() => {
    if (!fmtEl) return;
    syncFmtArrows();
    const ro = new ResizeObserver(syncFmtArrows);
    ro.observe(fmtEl);
    if (fmtEl.parentElement) ro.observe(fmtEl.parentElement);
    return () => ro.disconnect();
  });

  function onSelectionChange() {
    if (!selection()) return;
    refreshState();
    const cell = currentCell();
    if (cell?.closest("table")) {
      const saved = saveSel();
      if (saved) lastTableCursor = { cell, saved };
    } else {
      lastTableCursor = null;
    }
  }

  function refitFittedTables() {
    if (!root) return;
    for (const table of root.querySelectorAll("table")) {
      if (table.dataset.cellWrap !== "truncate") continue;
      if (hasFixedWidths(readTableWidths(table))) continue;
      applyTableColumnWidths(table, fittedTruncateWidths(table));
    }
  }

  function scheduleTableRefit() {
    if (resizeFrame) return;
    resizeFrame = requestAnimationFrame(() => {
      resizeFrame = 0;
      refitFittedTables();
    });
  }

  function startResizeObserver() {
    if (resizeObserver || typeof ResizeObserver === "undefined") return;
    resizeObserver = new ResizeObserver((entries) => {
      let changed = false;
      for (const entry of entries) {
        const width = entry.contentRect?.width ?? entry.target?.getBoundingClientRect?.().width ?? 0;
        const previous = observedWidths.get(entry.target);
        if (previous != null && Math.abs(previous - width) < 0.5) continue;
        observedWidths.set(entry.target, width);
        changed = true;
      }
      if (changed) scheduleTableRefit();
    });
    if (root) resizeObserver.observe(root);
  }

  onMount(async () => {
    document.addEventListener("selectionchange", onSelectionChange);
    stopDrop = await getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type !== "drop" || !root) return;
      const scale = window.devicePixelRatio || 1;
      const x = event.payload.position.x / scale;
      const y = event.payload.position.y / scale;
      const rect = root.getBoundingClientRect();
      if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) return;
      const range = document.caretRangeFromPoint?.(x, y);
      if (range && root.contains(range.startContainer)) placeCaret(range.startContainer, range.startOffset);
      stagePaths(event.payload.paths);
    }).catch(() => null);
    await tick();
    startResizeObserver();
    load();
  });

  onDestroy(() => {
    document.removeEventListener("selectionchange", onSelectionChange);
    resizeObserver?.disconnect();
    resizeObserver = null;
    if (resizeFrame) cancelAnimationFrame(resizeFrame);
    resizeFrame = 0;
    stopDrop?.();
    stopColDrag?.();
    stopColDrag = null;
    if (dirty && root) flush();
    clearTimeout(changeTimer);
    for (const pending of imageUrls.values()) pending.then(({ url }) => URL.revokeObjectURL(url)).catch(() => {});
  });

  const hist = $derived(history.commits ?? []);
</script>

<svelte:window onkeydown={(e) => { if (player && e.key === "Escape") { e.preventDefault(); closePlayer(); } }} />

<ViewerShell path={path || t("sin-titulo.capynote")} relativePath={untitled ? t("Nota sin guardar") : relativePath} {onFocusRequest} {controls} info={saving ? t("guardando…") : untitled ? t("solo en memoria · Ctrl+S para guardar") : dirty ? "●" : ""}>
  {#snippet actions()}
    <button class="minor" disabled={!canUndo || readOnly} onclick={undo} title={t("Deshacer (Ctrl+Z)")}>↶</button>
    <button class="minor" disabled={!canRedo || readOnly} onclick={redo} title={t("Rehacer (Ctrl+Y)")}>↷</button>
    <button class="act" class:on={showAttachments} onclick={toggleAttachments} title={t("Imágenes y textos pegados de la nota, con su número")}><Icon name="paperclip" size={13} /><span class="lbl">{t("Adjuntos")}</span></button>
    {#if historyOn}
      <button class:on={showHistory} onclick={() => { showExport = false; showAttachments = false; showHistory = !showHistory; }} class="act" title={t("Checkpoints guardados en la nota")}><Icon name="history" size={13} /><span class="lbl">{t("Historial")}</span> {history.total ?? 0}</button>
    {/if}
    <button class:on={showExport} onclick={() => { showHistory = false; showAttachments = false; showExport = !showExport; }} class="act" title={t("Markdown con imágenes para un agente")}><Icon name="share" size={13} /><span class="lbl">{t("Exportar prompt")}</span></button>
    <button class="act" onclick={save} disabled={saving || readOnly} title={t("Guardar (Ctrl+S)")}><Icon name="save" size={13} /><span class="lbl">{t("Guardar")}</span></button>
  {/snippet}

  <div class="note" style="--note-zoom:{zoom}">
    <div class="toolbar" role="toolbar" onfocusin={(e) => e.target.tagName === "BUTTON" && root?.focus()}>
      <input class="title" bind:value={title} oninput={() => changed(t("Título"))} placeholder={t("Título")} spellcheck="false" disabled={readOnly} />
      <span class="sep wide-only"></span>
      <!-- One row that scrolls sideways with arrows when the panel is narrow, instead of wrapping. -->
      <div class="fmt-wrap">
        {#if fmtCanLeft}
          <button class="fmt-arrow" onmousedown={(e) => e.preventDefault()} onclick={() => scrollFmt(-1)} aria-label={t("Desplazar barra a la izquierda")} title={t("Desplazar barra a la izquierda")}><Icon name="chevronLeft" size={12} /></button>
        {/if}
        <div class="fmt" bind:this={fmtEl} onwheel={scrollSideways} onscroll={syncFmtArrows}>
      <button class:on={active.type === "paragraph"} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => setBlockType("paragraph")} title={t("Texto (Ctrl+Alt+0)")}>P</button>
      {#each [1, 2, 3] as level}
        <button class:on={active.type === "heading" && active.level === level} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => setBlockType("heading", level)} title={t("Título {level} (Ctrl+Alt+{level})", { level })}>H{level}</button>
      {/each}
      <span class="sep"></span>
      <button class="b" class:on={active.bold} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => toggleMark("bold")} title={t("Negrita (Ctrl+B)")}>B</button>
      <button class="i" class:on={active.italic} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => toggleMark("italic")} title={t("Itálica (Ctrl+I)")}>I</button>
      <button class="u" class:on={active.underline} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => toggleMark("underline")} title={t("Subrayado (Ctrl+U)")}>U</button>
      <button class="s" class:on={active.strike} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => toggleMark("strike")} title={t("Tachado (Alt+Shift+5)")}>S</button>
      <button class:on={active.code} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => toggleMark("code")} title={t("Código (Ctrl+E)")}>&lt;/&gt;</button>
      <button class:on={active.link} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={openLinkBar} title="Link (Ctrl+K)">Link</button>
      <button disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={clearFormatting} title={t("Limpiar formato (Ctrl+\\)")}>{t("Limpiar")}</button>
      <span class="sep"></span>
      <button class:on={active.type === "bullet"} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => setBlockType("bullet", 1, true)} title={t("Viñetas (Ctrl+Shift+8)")}>•<span class="lbl sp">{t("Lista")}</span></button>
      <button class:on={active.type === "numbered"} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => setBlockType("numbered", 1, true)} title={t("Numerada (Ctrl+Shift+7)")}>1.<span class="lbl sp">{t("Lista")}</span></button>
      <button class:on={active.type === "check"} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => setBlockType("check", 1, true)} title={t("Checks (Ctrl+Shift+9)")}>☑<span class="lbl sp">{t("Tarea")}</span></button>
      <button class:on={active.type === "quote"} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => setBlockType("quote", 1, true)} title={t("Cita")}>❝</button>
      <button class:on={active.type === "codeblock"} disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => setBlockType("codeblock", 1, true)} title={t("Bloque de código")}>{"{ }"}</button>
      <span class="sep"></span>
      <button disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={pickImages} title={t("Insertar imagen (también pegar o arrastrar)")}>{t("Imagen")}</button>
      <button class:on={bigImages} onmousedown={(e) => e.preventDefault()} onclick={toggleBig} title={t("Mostrar las imágenes dentro del texto en vez de «Imagen #N»")}>{t("Ver imágenes")}</button>
      <button disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={insertTable} title={t("Insertar tabla")}>{t("Tabla")}</button>
      <button disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={insertDivider} title={t("Insertar divisor")}>―</button>
        </div>
        {#if fmtCanRight}
          <button class="fmt-arrow" onmousedown={(e) => e.preventDefault()} onclick={() => scrollFmt(1)} aria-label={t("Desplazar barra a la derecha")} title={t("Desplazar barra a la derecha")}><Icon name="chevronRight" size={12} /></button>
        {/if}
      </div>
    </div>

    {#if linkBar}
      <div class="subbar">
        <span>Link</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input bind:value={linkBar.url} disabled={readOnly} autofocus onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); applyLink(); } else if (e.key === "Escape") { linkBar = null; root.focus(); } }} />
        <button disabled={readOnly} onclick={applyLink}>{t("Aplicar")}</button>
        {#if linkBar.editing}<button disabled={readOnly} onclick={removeLink}>{t("Quitar link")}</button>{/if}
        <button onclick={() => { linkBar = null; root.focus(); }}>{t("Cancelar")}</button>
      </div>
    {:else if chipBar}
      <div class="subbar">
        <span>{MEDIA_LABEL[chipBar.img.dataset.media || "image"]}</span>
        <input bind:value={chipBar.caption} disabled={readOnly} placeholder={t("Pie")} onchange={commitCaption} onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); commitCaption(); } }} />
        <button onclick={() => openChip(chipBar.img)}>{chipBar.img.dataset.media ? t("Reproducir") : t("Abrir")}</button>
        <button disabled={readOnly} onclick={removeChip}>{t("Quitar")}</button>
      </div>
    {:else if tableActive}
      <div class="subbar">
        <span>{t("Tabla")}</span>
        <button disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => tableOp("addRow")}>{t("+ fila")}</button>
        <button disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => tableOp("addCol")}>{t("+ columna")}</button>
        <button disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => tableOp("delRow")}>{t("− fila")}</button>
        <button disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => tableOp("delCol")}>{t("− columna")}</button>
        <button
          disabled={readOnly}
          title={tableWrap === "truncate" ? t("Las celdas se cortan en una línea; clic para ajustar el texto") : t("Las celdas se ajustan en varias líneas; clic para cortar en una línea")}
          onmousedown={(e) => e.preventDefault()}
          onclick={toggleTableWrap}
        >{tableWrap === "truncate" ? t("Cortar") : t("Ajustar texto")}</button>
        <button disabled={readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => tableOp("remove")}>{t("Quitar tabla")}</button>
      </div>
    {/if}

    {#if showHistory}
      <div class="popover history">
        {#if historyError}
          <p class="empty">{t("historial: {error}", { error: historyError })}</p>
        {:else}
          {#each hist as c (c.hash)}
            <button class:current={c.hash === history.current} onclick={() => jump(c.hash)}>
              <span class="when">{fmtTime(c.at)}</span><span class="msg">{c.message}</span>{#if c.hash === history.current}<span class="here">{t("actual")}</span>{/if}
            </button>
          {:else}
            <p class="empty">{t("Todavía no hay checkpoints.")}</p>
          {/each}
        {/if}
      </div>
    {/if}
    {#if showAttachments}
      <div class="popover attachments">
        {#each attachments as item (item.el)}
          {#if item.paste}
            <button onclick={() => revealChip(item)} title={t("Ir al texto pegado y desplegarlo")}>
              <span class="thumb">¶</span>
              <span class="num">#{item.n}</span>
              <span class="msg">{item.name}</span>
              <span class="when">{t("{n} líneas", { n: item.lines })}</span>
            </button>
          {:else}
            <button onclick={() => revealChip(item)} ondblclick={() => openChip(item.el)} title={t("Clic: ir al adjunto · doble clic: abrir o reproducir")}>
              {#if item.media === "audio"}<span class="thumb">♪</span>
              {:else}{#await urlFor(item.staged) then { url }}{#if item.media === "video"}<video src={url} muted preload="metadata"></video>{:else}<img src={url} alt="" />{/if}{/await}{/if}
              <span class="num">#{item.n}</span>
              <span class="msg">{item.caption || item.name}</span>
              <span class="when">{fmtSize(item.size)}</span>
            </button>
          {/if}
        {:else}
          <p class="empty">{t("La nota no tiene imágenes.")}</p>
        {/each}
      </div>
    {/if}
    {#if showExport}
      <div class="popover export">
        <button onclick={() => exportPrompt("path")}>{t("Copiar ruta de prompt.md")}</button>
        <button onclick={() => exportPrompt("markdown")}>{t("Copiar markdown")}</button>
        {#if onSendToAgent}<button onclick={() => exportPrompt("agent")}>{t("Enviar a un agente…")}</button>{/if}
      </div>
    {/if}

    <div class="scroll">
      {#if error}
        <p class="error">{error}</p>
      {/if}
      {#if readOnly}
        <p class="notice">{t("Esta nota se guardó con una versión más nueva; se abre en solo lectura.")}</p>
      {/if}
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div
        class="doc"
        class:hidden={loading || error}
        bind:this={root}
        contenteditable={readOnly ? "false" : "true"}
        spellcheck="false"
        role="textbox"
        tabindex="0"
        aria-multiline="true"
        data-note-token={token}
        onbeforeinput={onBeforeInput}
        oninput={onInput}
        onkeydown={onKeyDown}
        onpaste={onPaste}
        oncopy={onCopy}
        onmousedown={onMouseDown}
        ondblclick={onTableDoubleClick}
        onmouseover={onMouseOver}
        onmouseout={onMouseOut}
        class:big={bigImages}
        onclick={onClick}
        ondragover={(e) => e.dataTransfer?.types.includes("text/x-capy-path") && e.preventDefault()}
        ondrop={onDrop}
      ></div>
    </div>
    {#if player}
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div class="player" onclick={(e) => e.target === e.currentTarget && closePlayer()}>
        <div class="box">
          <div class="meta"><span class="num">#{player.n}</span><span>{player.name}</span><button onclick={closePlayer} title={t("Cerrar (Esc)")}>✕</button></div>
          <!-- svelte-ignore a11y_media_has_caption -->
          {#if player.media === "video"}<video src={player.url} controls autoplay></video>
          {:else}<audio src={player.url} controls autoplay></audio>{/if}
        </div>
      </div>
    {/if}
    {#if preview}
      <div class="preview" style="left:{preview.left}px;{preview.top != null ? `top:${preview.top}px` : `bottom:${preview.bottom}px`}">
        {#if preview.media === "video"}<video src={preview.url} muted autoplay loop></video>
        {:else if preview.media === "audio"}<div class="audio">♪ {t("Doble clic para escuchar")}</div>
        {:else}<img src={preview.url} alt="" />{/if}
        <div class="meta"><span class="num">#{preview.n}</span><span>{preview.caption || preview.name}</span><span class="when">{fmtSize(preview.size)}</span></div>
      </div>
    {/if}
  </div>
</ViewerShell>

<style>
  .note { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg-card); }
  .toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 2px; padding: 6px 10px; border-bottom: 1px solid var(--line); flex-shrink: 0; }
  .fmt-wrap { display: flex; align-items: center; gap: 2px; flex: 1 1 0; min-width: 0; }
  .fmt { display: flex; align-items: center; gap: 2px; flex: 1 1 0; min-width: 0; overflow-x: auto; overflow-y: hidden; scrollbar-width: none; }
  .fmt::-webkit-scrollbar { display: none; }
  .fmt > * { flex-shrink: 0; }
  .toolbar button.fmt-arrow { display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; min-width: 20px; width: 20px; padding: 0; color: var(--fg-muted); }
  .sp { margin-left: 0.35em; }
  :global(.viewer header) .act { display: inline-flex; align-items: center; gap: 4px; white-space: nowrap; }
  /* Narrow panel: the title takes its own row, the formatting row scrolls, and the header keeps
     icons only, so nothing wraps (.docs/design.md). */
  @container pane (max-width: 620px) {
    .toolbar { flex-direction: column; flex-wrap: nowrap; align-items: stretch; gap: 4px; }
    .toolbar .title { flex: none; width: 100%; }
    .wide-only { display: none; }
    .fmt-wrap { flex: none; width: 100%; max-width: 100%; }
    .toolbar .lbl { display: none; }
  }
  .toolbar button, .subbar button, .popover button { background: none; border: 1px solid transparent; color: var(--fg-muted); border-radius: var(--radius-ctl); padding: 2px 7px; font: inherit; font-size: 12px; cursor: pointer; min-width: 26px; height: 26px; transition: background var(--ease), color var(--ease); }
  .toolbar button:hover, .subbar button:hover, .popover button:hover { background: var(--bg-hover); color: var(--fg); }
  .toolbar button.on { background: var(--bg-selected); color: var(--fg); }
  .toolbar .b { font-weight: 700; }
  .toolbar .i { font-style: italic; }
  .toolbar .u { text-decoration: underline; }
  .toolbar .s { text-decoration: line-through; }
  .sep { width: 1px; height: 16px; background: var(--line); margin: 0 4px; }
  .title { flex: 0 1 220px; min-width: 80px; height: 26px; background: transparent; border: 1px solid transparent; border-radius: var(--radius-ctl); color: var(--fg); font: inherit; font-weight: 600; padding: 0 6px; }
  .title:hover, .title:focus { border-color: var(--line); background: var(--bg-raised); outline: none; }
  .subbar { display: flex; align-items: center; gap: 6px; padding: 4px 10px; border-bottom: 1px solid var(--line); font-size: 12px; color: var(--fg-muted); flex-shrink: 0; }
  .subbar input { flex: 1; min-width: 0; height: 24px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg); font: inherit; padding: 0 8px; }
  .subbar input:focus { border-color: var(--accent); outline: none; }
  .popover { position: absolute; right: 10px; top: 44px; z-index: 5; display: flex; flex-direction: column; min-width: 240px; max-height: 60%; overflow: auto; padding: 4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); }
  .popover button { display: flex; gap: 10px; align-items: center; text-align: left; width: 100%; white-space: nowrap; flex-shrink: 0; }
  .popover .when { color: var(--fg-faint); font-variant-numeric: tabular-nums; }
  .popover .msg { flex: 1; color: var(--fg); }
  .popover .here { color: var(--accent); font-size: 11px; }
  .popover button.current { background: var(--bg-selected); }
  .popover .empty { margin: 8px; color: var(--fg-muted); font-size: 12px; }
  .scroll { flex: 1; min-height: 0; overflow: auto; }
  .error { color: var(--danger); padding: 16px 24px; }
  .notice { margin: 0; padding: 8px 24px; border-bottom: 1px solid var(--line); color: var(--fg-muted); font-size: 12px; }
  .doc { max-width: 860px; margin: 0 auto; padding: 20px 32px 40vh; outline: none; font-family: var(--font-ui); font-size: calc(14px * var(--note-zoom, 1)); line-height: 1.65; color: var(--fg); caret-color: var(--accent); word-wrap: break-word; counter-reset: num chip paste; }
  .doc.hidden { visibility: hidden; }
  .doc :global(> *) { margin: 0 0 6px; }
  .doc :global(h1) { font-size: 1.7em; line-height: 1.25; margin: 14px 0 8px; }
  .doc :global(h2) { font-size: 1.4em; line-height: 1.3; margin: 12px 0 6px; }
  .doc :global(h3) { font-size: 1.2em; margin: 10px 0 4px; }
  .doc :global(h4), .doc :global(h5), .doc :global(h6) { font-size: 1em; margin: 8px 0 4px; }
  .doc :global(blockquote) { border-left: 3px solid var(--line-focus); padding-left: 12px; color: var(--fg-muted); }
  .doc :global(pre) { font-family: var(--font-editor); font-size: 0.92em; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 10px 12px; white-space: pre-wrap; tab-size: 2; }
  .doc :global(code) { font-family: var(--font-editor); font-size: 0.92em; background: var(--bg-raised); border-radius: var(--radius-chip); padding: 1px 4px; }
  .doc :global(a) { color: var(--accent); text-decoration: underline; text-underline-offset: 2px; cursor: text; }
  .doc :global(hr) { border: 0; border-top: 1px solid var(--line-focus); margin: 14px 0; }
  .doc :global(.nlist) { position: relative; --i: 0; padding-left: calc(24px + var(--i) * 22px); }
  .doc :global(.nlist[data-indent="1"]) { --i: 1; }
  .doc :global(.nlist[data-indent="2"]) { --i: 2; }
  .doc :global(.nlist[data-indent="3"]) { --i: 3; }
  .doc :global(.nlist[data-indent="4"]) { --i: 4; }
  .doc :global(.nlist::before) { position: absolute; left: calc(var(--i) * 22px); width: 20px; color: var(--fg-muted); text-align: center; }
  .doc :global(.nlist[data-type="bullet"]::before) { content: "•"; }
  .doc :global(.nlist[data-type="numbered"]) { counter-increment: num; }
  .doc :global(:not(.nlist[data-type="numbered"]) + .nlist[data-type="numbered"]), .doc :global(.nlist[data-type="numbered"]:first-child) { counter-reset: num 1; counter-increment: none; }
  .doc :global(.nlist[data-type="numbered"]::before) { content: counter(num) "."; font-variant-numeric: tabular-nums; left: calc(var(--i) * 22px - 16px); width: 34px; padding-right: 2px; text-align: right; white-space: nowrap; box-sizing: border-box; }
  .doc :global(.nlist[data-type="check"]::before) { content: ""; top: 0.35em; left: calc(var(--i) * 22px + 3px); width: 13px; height: 13px; border: 1.5px solid var(--fg-muted); border-radius: 4px; cursor: pointer; box-sizing: border-box; }
  .doc :global(.nlist[data-type="check"][data-checked="true"]::before) { background: var(--accent); border-color: var(--accent); }
  .doc :global(.nlist[data-type="check"][data-checked="true"]) { color: var(--fg-muted); text-decoration: line-through; }
  .doc :global(table) { border-collapse: collapse; margin: 8px 0; }
  .doc :global(td) { position: relative; border: 1px solid var(--line-focus); padding: 4px 10px; min-width: 60px; vertical-align: top; }
  .doc :global(table.table-resized) { min-width: 0; }
  .doc :global(table.cells-wrap:not(.table-resized)) { width: 100%; max-width: 100%; min-width: 0; }
  .doc :global(table.cells-wrap td) { min-width: 60px; word-break: normal; overflow-wrap: break-word; }
  .doc :global(table.cells-truncate) { table-layout: fixed; width: 100%; min-width: 0; max-width: 100%; }
  .doc :global(table.cells-truncate td) { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .doc :global(.col-resize) {
    position: absolute;
    top: 0;
    right: 0;
    z-index: 2;
    width: 10px;
    height: 100%;
    cursor: col-resize;
    outline: none;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }
  .doc :global(.col-resize::after) {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    right: 0;
    width: 2px;
    background: var(--accent);
    opacity: 0;
    transition: opacity var(--ease);
  }
  .doc :global(td:hover > .col-resize::after),
  .doc :global(.col-resize:hover::after),
  .doc :global(.col-resize:focus-visible::after),
  .doc :global(.col-resize.kbd-focus::after),
  .doc :global(.col-resize:active::after) { opacity: 1; }
  .doc :global(table.table-measure-clone) {
    position: absolute;
    visibility: hidden;
    left: -99999px;
    top: 0;
    pointer-events: none;
    table-layout: auto;
    width: max-content;
    max-width: none;
    min-width: 0;
    margin: 0;
  }
  .doc :global(table.table-measure-clone td), .doc :global(table.table-measure-clone th) {
    white-space: nowrap;
    width: auto;
    max-width: none;
    min-width: 0;
    overflow: visible;
    text-overflow: clip;
  }
  .doc :global(.nchip) { counter-increment: chip; display: inline-flex; align-items: center; gap: 6px; height: 1.55em; padding: 0 8px; margin: 0 2px; vertical-align: 0.05em; line-height: 1; font-size: 0.85em; color: var(--accent); background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-chip); cursor: pointer; user-select: none; white-space: nowrap; transition: border-color var(--ease); }
  .doc :global(.nchip::before) { content: "Imagen #" counter(chip); font-variant-numeric: tabular-nums; }
  .doc :global(.nchip[data-media="video"]::before) { content: "▶ Video #" counter(chip); }
  .doc :global(.nchip[data-media="audio"]::before) { content: "♪ Audio #" counter(chip); }
  .doc :global(.nchip[data-caption]:not([data-caption=""])::after) { content: attr(data-caption); color: var(--fg-muted); max-width: 24ch; overflow: hidden; text-overflow: ellipsis; }
  .doc :global(.nchip:hover), .doc :global(.nchip.flash) { border-color: var(--accent); }
  .doc :global(.nchip.selected) { border-color: var(--accent); outline: 1px solid var(--accent); outline-offset: 1px; background: color-mix(in srgb, var(--accent) 14%, var(--bg-raised)); }
  .doc :global(.nchip.broken) { border-style: dashed; border-color: var(--danger); }
  .doc.big :global(.nchip:not([data-media])) { width: var(--w); height: var(--h); max-width: 100%; padding: 0; margin: 4px 2px; vertical-align: middle; background-image: var(--img); background-size: contain; background-repeat: no-repeat; background-position: center; border-radius: var(--radius-ctl); }
  .doc.big :global(.nchip:not([data-media])::before), .doc.big :global(.nchip:not([data-media])::after) { content: none; }
  .doc :global(pre[data-extra*='"paste":true']) { counter-increment: paste; position: relative; padding-top: 30px; }
  .doc :global(pre[data-extra*='"paste":true']::before) { content: "Texto pegado #" counter(paste) " · " attr(data-lines) " líneas"; position: absolute; top: 7px; left: 12px; font-family: var(--font-ui); font-size: 12px; color: var(--accent); cursor: pointer; }
  .doc :global(pre[data-extra*='"paste":true']:not([data-open="true"])) { height: 30px; overflow: hidden; padding-bottom: 0; cursor: pointer; user-select: none; }
  :global(:root:lang(en)) .doc:not(.big) :global(.nchip:not([data-media])::before) { content: "Image #" counter(chip); }
  :global(:root:lang(en)) .doc :global(pre[data-extra*='"paste":true']::before) { content: "Pasted text #" counter(paste) " · " attr(data-lines) " lines"; }
  :global(:root:lang(en)) .doc :global(pre[data-extra*='"paste":true']:not([data-open="true"])::after) { content: "click to view"; }
  .doc :global(pre[data-extra*='"paste":true']:not([data-open="true"])::after) { content: "clic para ver"; position: absolute; top: 7px; right: 12px; font-family: var(--font-ui); font-size: 11px; color: var(--fg-faint); }
  .doc :global(pre[data-extra*='"paste":true'].flash) { border-color: var(--accent); }
  .attachments .thumb { width: 44px; height: 32px; display: grid; place-items: center; flex-shrink: 0; border: 1px solid var(--line); border-radius: var(--radius-chip); color: var(--fg-muted); }
  .preview { position: fixed; z-index: 90; width: 420px; padding: 6px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); pointer-events: none; }
  .preview video { display: block; max-width: 100%; max-height: 280px; margin: 0 auto; border-radius: var(--radius-ctl); background: #000; }
  .preview .audio { padding: 10px 4px; color: var(--fg-muted); font-size: 12px; }
  .attachments video { width: 44px; height: 32px; object-fit: cover; border-radius: var(--radius-chip); border: 1px solid var(--line); flex-shrink: 0; background: #000; }
  .player { position: absolute; inset: 0; z-index: 95; display: grid; place-items: center; background: color-mix(in srgb, var(--bg) 70%, transparent); }
  .player .box { max-width: min(92%, 960px); padding: 8px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); }
  .player .meta { display: flex; gap: 8px; align-items: center; padding: 0 2px 8px; font-size: 12px; color: var(--fg); }
  .player .meta span:nth-child(2) { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .player .meta button { color: var(--fg-muted); }
  .player video { display: block; max-width: 100%; max-height: 70vh; border-radius: var(--radius-ctl); background: #000; }
  .player audio { display: block; width: min(480px, 80vw); }
  .preview img { display: block; max-width: 100%; max-height: 280px; margin: 0 auto; border-radius: var(--radius-ctl); }
  .preview .meta { display: flex; gap: 8px; align-items: center; padding: 6px 2px 0; font-size: 12px; color: var(--fg); }
  .preview .meta span:nth-child(2) { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .num { color: var(--accent); font-variant-numeric: tabular-nums; min-width: 2.2em; }
  .attachments img { width: 44px; height: 32px; object-fit: cover; border-radius: var(--radius-chip); border: 1px solid var(--line); flex-shrink: 0; }
  .attachments button { min-height: 40px; }
  .attachments .msg { overflow: hidden; text-overflow: ellipsis; }
  .doc :global(::selection) { background: color-mix(in srgb, var(--accent) 30%, transparent); }
</style>
