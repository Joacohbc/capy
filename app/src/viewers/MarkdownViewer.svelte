<script>
  import { openLink } from "@/lib/links.js";
  import { secureLink } from "@/lib/webUrl.js";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { writeText } from "@/lib/clipboard.js";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { LOAD } from "@/lib/freshness.js";
  import Icon from "@/lib/Icon.svelte";
  import { svgIcon } from "@/icons/catalog.js";
  import {
    clampDiagramZoom,
    fitDiagramZoom,
    hasSelection,
    MAX_MERMAID,
    MAX_MERMAID_CHARS,
    mermaidConfig,
    MIN_DIAGRAM_FIT,
    parseViewBox,
    renderMarkdown,
    resolveRelative,
    sanitizeGithubHtml,
    selectAllContents,
    slugifyHeading,
    stepDiagramZoom,
  } from "@/viewers/markdown.js";
  import { isOtherWidth, linkOf, showDrawing, themeTokens } from "@/viewers/drawing.js";
  import { isSharedMemory, linkRemoteImages, loadsNothing, openDiagramFrame } from "@/viewers/offline.js";
  import {
    cloneTableForExpand,
    EXPAND_CLICK_DELAY_MS,
    expandTargetOf,
    focusTrapTarget,
    frameTables,
    isExpandBlocked,
    shouldExpandAfterPointer,
    topLevelTables,
  } from "@/viewers/markdownExpand.js";
  import { COLUMN_STEP, COLUMN_STEP_LARGE, fitTruncateWidths, hasFixedWidths, materializeColumnWidths, normalizeColumnWidths, resetColumn, resizeColumn } from "@/viewers/tableWidths.js";
  import { applyTableColumnWidths, applyTableCellWrap, clearHoverTooltips, ensureColumnHandles, handleForColumn, handleTableTooltipHover, measureColumnWidths, measureNaturalColumnWidths, resolveTableColumnTarget } from "@/viewers/tableDom.js";
  import {
    activateMatch,
    applyHighlights,
    clearHighlights,
    extractSelectionQuery,
    FIND_DEBOUNCE_MS,
    stepMatchIndex,
  } from "@/viewers/markdownFind.js";
  import { highlightCode } from "@/viewers/codeHighlight.js";
  import { applyAnchor, createAnchorTracker, createRestorer, normalizeAnchor, sameView } from "@/viewers/scrollAnchor.js";
  import { extensionOf, MIME } from "@/viewers/kinds.js";
  import { t } from "@/lib/i18n.js";

  const MAX_IMAGES = 50;
  const GITHUB_DEBOUNCE_MS = 700;
  const GH_STYLE_ID = "capy-gh-md-css";
  let mermaidSeq = 0;

  async function ensureGithubCss() {
    const isLight = document.documentElement.dataset.light === "1";
    const variant = isLight ? "light" : "dark";
    let el = document.getElementById(GH_STYLE_ID);
    if (el && el.dataset.variant === variant) return;
    const mod = isLight
      ? await import("github-markdown-css/github-markdown-light.css?inline")
      : await import("github-markdown-css/github-markdown-dark.css?inline");
    el = document.getElementById(GH_STYLE_ID);
    if (!el) {
      el = document.createElement("style");
      el.id = GH_STYLE_ID;
      document.head.appendChild(el);
    }
    el.dataset.variant = variant;
    el.textContent = mod.default;
  }

  let {
    path,
    remoteHost = null,
    relativePath,
    focused = false,
    zoom = 1,
    /** Inside another panel, which has its own header. */
    isBare = false,
    /** The titles of the document each time it is drawn: `{ text, level }`. */
    onTitles = () => {},
    onZoom = () => {},
    themeTick = 0,
    tokenColors = null,
    controls = null,
    onOpenText,
    onOpenPath,
    onNotice,
    onFocusRequest,
    viewState = null,
    onViewState = () => {},
    tableCells = "wrap",
    tableState = null,
    onTableState = () => {},
  } = $props();

  let html = $state("");
  let error = $state("");
  // Saved reading position (panel `state.view`): read once, the panel remounts on every tab switch.
  // GitHub mode is not restored: it would call the GitHub API (uncached) on every tab switch.
  const savedView = untrack(() => viewState);
  let mode = $state("local");
  let loading = $state(false);
  let expanded = $state(null);
  let lightboxHost = $state(null);
  let expandedSvg = null;
  let tableHost = $state(null);
  let expandCloseBtn = $state(null);
  let downAt = null;
  let expandTimer = null;
  let tableStates = $state(untrack(() => normalizeTableStates(tableState)));
  let stopTableDrag = null;
  let suppressTableClick = false;
  let columnFocusReturn = null;
  let lastTableCursor = null;
  let resizeObserver = null;
  let resizeFrame = 0;
  const observedWidths = new WeakMap();
  const diagramRefits = new WeakMap();
  const diagramObserver = typeof ResizeObserver === "undefined" ? null : new ResizeObserver((entries) => entries.forEach(({ target }) => diagramRefits.get(target)?.()));
  const diagramData = new WeakMap();
  let findOpen = $state(false);
  let findQuery = $state("");
  let findCase = $state(false);
  let findTotal = $state(0);
  let findIndex = $state(-1);
  let findTruncated = $state(false);
  let findSettled = $state(false);
  let findInput = $state(null);
  let scrollEl;
  let article;
  let findGroups = [];
  let findTimer = null;
  let blobs = [];
  let isEmpty = $state(false);
  // It may not use the network: an address can carry what the agent read.
  const isFromAgent = $derived(isBare || isSharedMemory(path));
  let renderGen = 0;
  let loadGen = 0;
  let lastText = null;
  let shell;
  let pendingAnchor = normalizeAnchor(savedView);
  let restorer = null;
  let tracker = null;

  function alertLabels() {
    return {
      note: t("Nota"),
      tip: t("Consejo"),
      important: t("Importante"),
      warning: t("Advertencia"),
      caution: t("Precaución"),
    };
  }

  function releaseImages() {
    for (const url of blobs) URL.revokeObjectURL(url);
    blobs = [];
  }

  /** Local images become blob URLs (the webview cannot read files); remote ones load directly. */
  async function loadImages() {
    if (!article) return;
    releaseImages();
    if (isFromAgent) linkRemoteImages(article);
    const images = [...article.querySelectorAll("img[data-src]")].slice(0, MAX_IMAGES);
    for (const img of images) {
      const src = img.dataset.src;
      if (/^https:/i.test(src)) { img.src = src; continue; }
      const local = resolveRelative(path, src);
      if (!local) continue;
      invoke("file_bytes", { path: local, host: remoteHost }).then((buffer) => {
        const url = URL.createObjectURL(new Blob([buffer], { type: MIME[extensionOf(local)] ?? "image/png" }));
        blobs.push(url);
        img.src = url;
      }).catch(() => {});
    }
  }

  /** Adds a language badge + copy button to code blocks and highlights them on demand. */
  async function enhanceCodeBlocks(gen) {
    if (!article) return;
    const blocks = [...article.querySelectorAll(".code-block")];
    for (const block of blocks) {
      const codeEl = block.querySelector("code") ?? block.querySelector("pre");
      if (!codeEl) continue;
      const raw = block.dataset.source ?? codeEl.textContent ?? "";
      block.dataset.source = raw;

      if (!block.querySelector(".code-toolbar")) {
        const bar = document.createElement("div");
        bar.className = "code-toolbar";
        const lang = block.dataset.lang || "";
        if (lang) {
          const badge = document.createElement("span");
          badge.className = "code-lang";
          badge.textContent = lang;
          bar.appendChild(badge);
        }
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "copy-btn";
        btn.textContent = t("Copiar");
        bar.appendChild(btn);
        block.prepend(bar);
      }

      const lang = codeEl.dataset.lang;
      if (!lang) continue;
      const highlighted = await highlightCode(raw, lang, tokenColors);
      if (gen !== renderGen || !highlighted) continue;
      codeEl.innerHTML = highlighted;
    }
    if (gen === renderGen && findOpen && findQuery) {
      runFind({ preserveIndex: true, scroll: false });
    }
  }

  function applySvgZoom(viewport, svgEl, natW, natH, nextScale, prevScale, pointer = null) {
    const scale = clampDiagramZoom(nextScale, MIN_DIAGRAM_FIT);
    if (pointer && prevScale) {
      const rect = viewport.getBoundingClientRect();
      const ox = pointer.x - rect.left;
      const oy = pointer.y - rect.top;
      const ratio = scale / prevScale;
      const targetLeft = (viewport.scrollLeft + ox) * ratio - ox;
      const targetTop = (viewport.scrollTop + oy) * ratio - oy;
      svgEl.style.width = `${Math.round(natW * scale)}px`;
      svgEl.style.height = `${Math.round(natH * scale)}px`;
      viewport.scrollLeft = Math.max(0, targetLeft);
      viewport.scrollTop = Math.max(0, targetTop);
    } else {
      svgEl.style.width = `${Math.round(natW * scale)}px`;
      svgEl.style.height = `${Math.round(natH * scale)}px`;
    }
    return scale;
  }

  function enableDragPan(viewport) {
    viewport.addEventListener("mousedown", (e) => {
      if (e.button !== 0 || e.target.closest("button")) return;
      const startX = e.clientX;
      const startY = e.clientY;
      const startLeft = viewport.scrollLeft;
      const startTop = viewport.scrollTop;
      let moved = false;
      const move = (ev) => {
        const dx = ev.clientX - startX;
        const dy = ev.clientY - startY;
        if (!moved && Math.hypot(dx, dy) < 4) return;
        moved = true;
        viewport.classList.add("panning");
        viewport.scrollLeft = startLeft - dx;
        viewport.scrollTop = startTop - dy;
      };
      const up = () => {
        viewport.classList.remove("panning");
        window.removeEventListener("mousemove", move);
        window.removeEventListener("mouseup", up);
      };
      window.addEventListener("mousemove", move);
      window.addEventListener("mouseup", up);
    });
  }

  function mountMermaidInteractive(block, svgMarkup) {
    const bar = document.createElement("div");
    bar.className = "mmd-toolbar";

    const viewport = document.createElement("div");
    viewport.className = "mmd-viewport";
    viewport.setAttribute("data-zoom-self", "1");

    const svgEl = showDrawing(viewport, svgMarkup);
    if (!svgEl) { block.replaceChildren(viewport); return; }

    const parsed = parseViewBox(svgEl.getAttribute("viewBox"));
    const natW = parsed?.width ?? (parseFloat(svgEl.getAttribute("width")) || 800);
    const natH = parsed?.height ?? (parseFloat(svgEl.getAttribute("height")) || 400);
    svgEl.removeAttribute("width");
    svgEl.removeAttribute("height");
    svgEl.style.margin = "0 auto";

    const mkBtn = (content, title, onClick) => {
      const b = document.createElement("button");
      b.type = "button";
      if (typeof content === "string") b.textContent = content;
      else {
        b.append(content);
        b.setAttribute("aria-label", title);
      }
      b.title = title;
      b.addEventListener("click", (ev) => { ev.stopPropagation(); onClick(); });
      return b;
    };

    const pctBtn = mkBtn("100%", t("Tamaño real (100%)"), () => setScale(1));
    pctBtn.className = "mmd-pct";

    let scale = 1;
    const setScale = (next, pointer = null) => {
      scale = applySvgZoom(viewport, svgEl, natW, natH, next, scale, pointer);
      pctBtn.textContent = `${Math.round(scale * 100)}%`;
    };
    const minScale = isBare ? MIN_DIAGRAM_FIT : undefined;
    const step = (delta) => stepDiagramZoom(scale, delta, minScale);
    let fitted = null;
    const fit = () => {
      setScale(fitDiagramZoom(natW, Math.max(isBare ? 1 : 200, block.clientWidth - 28), minScale));
      fitted = { scale, width: block.clientWidth };
    };
    // A zoom that the user chose stays.
    const refit = () => scale === fitted.scale && isOtherWidth(fitted.width, block.clientWidth) && fit();

    bar.append(
      mkBtn(svgIcon("zoomOut", 14), t("Alejar"), () => setScale(step(-1))),
      pctBtn,
      mkBtn(svgIcon("zoomIn", 14), t("Acercar"), () => setScale(step(1))),
      mkBtn(t("Ajustar"), t("Ajustar"), fit),
      mkBtn(svgIcon("maximize", 14), t("Expandir diagrama"), () => openDiagram(svgMarkup, natW, natH)),
    );

    viewport.addEventListener("wheel", (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      e.stopPropagation();
      setScale(step(e.deltaY < 0 ? 1 : -1), { x: e.clientX, y: e.clientY });
    }, { passive: false });

    enableDragPan(viewport);
    diagramData.set(block, { svgMarkup, natW, natH });
    block.replaceChildren(bar, viewport);
    fit();
    diagramRefits.set(block, refit);
    diagramObserver?.observe(block);
  }

  /** Moves the expanded view to <body>: panes are size containers, which would clip position:fixed. */
  function portal(node) {
    document.body.appendChild(node);
    return { destroy() { node.remove(); } };
  }

  function closeExpanded() {
    clearTimeout(expandTimer);
    expandTimer = null;
    if (!expanded) return;
    if (expanded.kind === "table" && tableHost) {
      resizeObserver?.unobserve(tableHost);
      observedWidths.delete(tableHost);
    }
    expanded = null;
    scrollEl?.focus({ preventScroll: true });
  }

  function normalizeTableStates(raw) {
    const out = {};
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return out;
    for (const [key, value] of Object.entries(raw)) {
      if (!/^\d+$/.test(key) || !value || typeof value !== "object" || Array.isArray(value)) continue;
      const entry = {};
      if (Array.isArray(value.colWidths)) entry.colWidths = normalizeColumnWidths(value.colWidths);
      if (value.cellWrap === "wrap" || value.cellWrap === "truncate") entry.cellWrap = value.cellWrap;
      if (Object.keys(entry).length) out[key] = entry;
    }
    return out;
  }

  function getTableState(index) {
    return tableStates[String(index)] ?? {};
  }

  function effectiveWrap(index) {
    const stored = getTableState(index).cellWrap;
    if (stored === "wrap" || stored === "truncate") return stored;
    return tableCells === "truncate" ? "truncate" : "wrap";
  }

  function commitTableState(index, patch) {
    const key = String(index);
    const next = { ...tableStates, [key]: { ...(tableStates[key] ?? {}), ...patch } };
    tableStates = next;
    onTableState(next);
  }

  function tableCopies(index) {
    const selector = `table[data-table-index="${String(index)}"]`;
    const out = [];
    if (article) for (const table of article.querySelectorAll(selector)) out.push(table);
    if (tableHost) for (const table of tableHost.querySelectorAll(selector)) out.push(table);
    return out;
  }

  function wrapLabel(mode) {
    return mode === "truncate" ? t("Cortar") : t("Ajustar texto");
  }

  function wrapTitle(mode) {
    return mode === "truncate"
      ? t("Las celdas se cortan en una línea; clic para ajustar el texto")
      : t("Las celdas se ajustan en varias líneas; clic para cortar en una línea");
  }

  function updateWrapButton(btn, mode) {
    if (!btn) return;
    btn.textContent = wrapLabel(mode);
    btn.title = wrapTitle(mode);
    btn.removeAttribute("aria-pressed");
  }

  function tableAvailableWidth(table) {
    const host = table?.closest?.(".md-expand-body") ?? table?.closest?.(".table-wrap") ?? table?.parentElement;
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

  function displayWidths(table, state, mode) {
    if (hasFixedWidths(state.colWidths)) return state.colWidths;
    if (mode === "truncate") return fittedTruncateWidths(table);
    return state.colWidths ?? [];
  }

  function primaryTable(index) {
    const selector = `table[data-table-index="${String(index)}"]`;
    return tableHost?.querySelector?.(selector) ?? article?.querySelector?.(selector) ?? null;
  }

  function applyTableState(index) {
    const state = getTableState(index);
    const mode = effectiveWrap(index);
    for (const table of tableCopies(index)) {
      applyTableColumnWidths(table, displayWidths(table, state, mode));
      applyTableCellWrap(table, mode);
    }
    const original = article ? topLevelTables(article)[index] : null;
    updateWrapButton(original?.closest(".table-frame")?.querySelector("button.md-wrap-btn"), mode);
  }

  function syncTables(root) {
    if (!root) return;
    topLevelTables(root).forEach((table, index) => {
      table.dataset.tableIndex = String(index);
      ensureColumnHandles(table, { label: t("Redimensionar columna") });
      const state = getTableState(index);
      const mode = effectiveWrap(index);
      applyTableColumnWidths(table, displayWidths(table, state, mode));
      applyTableCellWrap(table, mode);
      updateWrapButton(table.closest(".table-frame")?.querySelector("button.md-wrap-btn"), mode);
    });
  }

  function toggleTableWrap(index) {
    if (index < 0) return;
    const next = effectiveWrap(index) === "truncate" ? "wrap" : "truncate";
    commitTableState(index, { cellWrap: next });
    applyTableState(index);
  }

  function clearTableTooltips() {
    clearHoverTooltips(article);
    clearHoverTooltips(tableHost);
  }

  function tableInfoFromHandle(handle) {
    const table = handle?.closest?.("table");
    const index = Number(table?.dataset.tableIndex ?? -1);
    const col = Number(handle?.dataset.col);
    if (!table || !Number.isInteger(index) || index < 0 || !Number.isInteger(col) || col < 0) return null;
    return { table, index, col };
  }

  function startColumnDrag(e) {
    if (e.button !== 0) return false;
    const info = tableInfoFromHandle(e.target?.closest?.(".col-resize"));
    if (!info) return false;
    if (stopTableDrag) {
      stopTableDrag();
      stopTableDrag = null;
    }
    e.preventDefault();
    e.stopPropagation();
    downAt = { x: e.clientX, y: e.clientY };
    const startX = e.clientX;
    let last = { x: e.clientX, y: e.clientY };
    const base = materializeColumnWidths(getTableState(info.index).colWidths, measureColumnWidths(info.table));
    let moved = false;
    let latest = null;
    const move = (ev) => {
      const dx = ev.clientX - startX;
      if (!moved && dx === 0) return;
      moved = true;
      last = { x: ev.clientX, y: ev.clientY };
      latest = resizeColumn(base, info.col, dx);
      for (const table of tableCopies(info.index)) applyTableColumnWidths(table, latest);
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      stopTableDrag = null;
      if (!moved || !latest) return;
      downAt = last;
      suppressTableClick = true;
      window.setTimeout(() => { suppressTableClick = false; }, 0);
      commitTableState(info.index, { colWidths: latest });
      applyTableState(info.index);
    };
    stopTableDrag = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    return true;
  }

  function resetTableColumn(index, col) {
    const state = getTableState(index);
    if (!hasFixedWidths(state.colWidths) || state.colWidths?.[col] == null) return;
    const next = resetColumn(state.colWidths, col);
    commitTableState(index, { colWidths: next });
    applyTableState(index);
  }

  function stepTableColumn(index, col, delta) {
    const target = primaryTable(index) ?? tableCopies(index)[0];
    if (!target) return;
    const base = materializeColumnWidths(getTableState(index).colWidths, measureColumnWidths(target));
    const next = resizeColumn(base, col, delta);
    commitTableState(index, { colWidths: next });
    applyTableState(index);
  }

  function handleColumnResizeKey(e) {
    const info = tableInfoFromHandle(e.target?.closest?.(".col-resize"));
    if (!info) return false;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      restoreColumnFocus(e.target?.closest?.(".col-resize")?.closest("th, td") ?? null);
      return true;
    }
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      e.preventDefault();
      e.stopPropagation();
      const step = e.shiftKey ? COLUMN_STEP_LARGE : COLUMN_STEP;
      stepTableColumn(info.index, info.col, e.key === "ArrowRight" ? step : -step);
      return true;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      resetTableColumn(info.index, info.col);
      return true;
    }
    return false;
  }

  function tableCellFromNode(node) {
    const el = node?.nodeType === 1 ? node : node?.parentElement;
    const cell = el?.closest?.("td, th") ?? null;
    if (!cell) return null;
    if (article?.contains(cell) || tableHost?.contains(cell)) return cell;
    return null;
  }

  function trackTableCursor() {
    const sel = window.getSelection?.();
    const node = sel?.anchorNode;
    if (!node) return;
    if (expanded?.kind === "table") {
      if (!tableHost?.contains(node)) return;
      const cell = tableCellFromNode(node);
      lastTableCursor = cell ? { cell, range: sel?.rangeCount ? sel.getRangeAt(0).cloneRange() : null } : null;
      return;
    }
    if (!article?.contains(node) && !tableHost?.contains(node)) return;
    const cell = tableCellFromNode(node);
    lastTableCursor = cell ? { cell, range: sel?.rangeCount ? sel.getRangeAt(0).cloneRange() : null } : null;
  }

  function resolveTableTarget(node) {
    const expandedHost = expanded?.kind === "table" ? tableHost ?? null : null;
    return resolveTableColumnTarget({
      node,
      root: article ?? null,
      expandedHost,
      expandedIndex: expandedHost ? expanded.index : null,
    });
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

  function firstVisibleTableIn(scope, host) {
    const bounds = host?.getBoundingClientRect?.();
    const hasBounds = bounds && bounds.width > 0 && bounds.height > 0;
    for (const table of topLevelTables(scope)) {
      const rect = table.getBoundingClientRect?.();
      if (!rect || rect.width <= 0 || rect.height <= 0) continue;
      if (hasBounds && !(rect.bottom > bounds.top && rect.top < bounds.bottom && rect.right > bounds.left && rect.left < bounds.right)) continue;
      return table;
    }
    return null;
  }

  function firstVisibleTable() {
    if (expanded) {
      if (expanded.kind !== "table" || !tableHost?.isConnected) return null;
      return firstVisibleTableIn(tableHost, tableHost.closest(".md-expand-body") ?? scrollEl);
    }
    return article ? firstVisibleTableIn(article, scrollEl) : null;
  }

  function restoreColumnFocus(fallbackCell = null) {
    const ret = columnFocusReturn;
    columnFocusReturn = null;
    const cell = ret?.cell?.isConnected ? ret.cell : fallbackCell?.isConnected ? fallbackCell : null;
    if (!cell) {
      scrollEl?.focus({ preventScroll: true });
      return;
    }
    if (!cell.hasAttribute("tabindex")) cell.setAttribute("tabindex", "-1");
    cell.focus?.({ preventScroll: true });
    if (ret?.range && cell.contains(ret.range.commonAncestorContainer)) {
      const sel = window.getSelection?.();
      if (sel) {
        sel.removeAllRanges();
        sel.addRange(ret.range);
      }
    }
  }

  export function focusColumnResize() {
    const active = document.activeElement;
    const sel = window.getSelection?.();
    let target = null;
    if (active?.closest?.(".col-resize")) target = resolveTableTarget(active);
    if (!target && sel?.anchorNode) target = resolveTableTarget(sel.anchorNode);
    if (!target) {
      const el = active?.nodeType === 1 ? active : active?.parentElement;
      if (el) target = resolveTableTarget(el);
    }
    if (!target && lastTableCursor?.cell?.isConnected) {
      const anchorInScope = sel?.anchorNode && (expanded?.kind === "table" ? tableHost?.contains(sel.anchorNode) : (article?.contains(sel.anchorNode) || tableHost?.contains(sel.anchorNode)));
      if (!anchorInScope) target = resolveTableTarget(lastTableCursor.cell);
    }
    if (!target) {
      const table = firstVisibleTable();
      let handle = table?.querySelector(".col-resize") ?? null;
      if (!handle && table) {
        ensureColumnHandles(table, { label: t("Redimensionar columna") });
        handle = table.querySelector(".col-resize");
      }
      if (!handle) {
        onNotice?.(t("No hay tablas visibles"));
        return false;
      }
      columnFocusReturn = { cell: handle.closest("th, td"), range: null };
      focusResizeHandle(handle);
      return true;
    }
    let handle = handleForColumn(target.table, target.col);
    if (!handle) {
      ensureColumnHandles(target.table, { label: t("Redimensionar columna") });
      handle = handleForColumn(target.table, target.col);
    }
    if (!handle) return false;
    const range = target.cell && sel?.rangeCount && target.cell.contains(sel.getRangeAt(0).commonAncestorContainer)
      ? sel.getRangeAt(0).cloneRange()
      : null;
    columnFocusReturn = { cell: target.cell ?? handle.closest("th, td"), range };
    focusResizeHandle(handle);
    return true;
  }

  function onTableDoubleClick(e) {
    const info = tableInfoFromHandle(e.target?.closest?.(".col-resize"));
    if (!info) return;
    e.preventDefault();
    e.stopPropagation();
    resetTableColumn(info.index, info.col);
  }

  function onExpandedMouseDown(e) {
    startColumnDrag(e);
  }

  function openTable(table) {
    const index = Number(table.dataset.tableIndex ?? -1);
    expanded = { kind: "table", index };
    tick().then(() => {
      if (!tableHost || expanded?.kind !== "table") return;
      const clone = cloneTableForExpand(table);
      tableHost.replaceChildren(clone);
      resizeObserver?.observe(tableHost);
      if (index >= 0) {
        clone.dataset.tableIndex = String(index);
        ensureColumnHandles(clone, { label: t("Redimensionar columna") });
        const state = getTableState(index);
        if (effectiveWrap(index) === "truncate" && !hasFixedWidths(state.colWidths)) {
          applyTableColumnWidths(clone, []);
          applyTableCellWrap(clone, "wrap");
          const fitted = fittedTruncateWidths(clone);
          applyTableColumnWidths(clone, fitted);
          applyTableCellWrap(clone, "truncate");
        }
        applyTableState(index);
      }
      expandCloseBtn?.focus({ preventScroll: true });
    });
  }

  function openExpandTarget(target) {
    if (!target?.el.isConnected) return;
    if (target.kind === "table") { openTable(target.el); return; }
    const data = diagramData.get(target.el);
    if (data) openDiagram(data.svgMarkup, data.natW, data.natH);
  }

  function openDiagram(svgMarkup, natW, natH) {
    expanded = { kind: "diagram", svgMarkup, natW, natH, scale: 1 };
    tick().then(() => {
      if (!lightboxHost || expanded?.kind !== "diagram") return;
      expandCloseBtn?.focus({ preventScroll: true });
      const svgEl = showDrawing(lightboxHost, svgMarkup);
      if (!svgEl) return;
      svgEl.removeAttribute("width");
      svgEl.removeAttribute("height");
      svgEl.style.margin = "auto";
      expandedSvg = svgEl;
      const fit = fitDiagramZoom(natW, Math.max(300, lightboxHost.clientWidth - 48));
      expanded = { ...expanded, scale: applySvgZoom(lightboxHost, svgEl, natW, natH, fit, 1) };
      enableDragPan(lightboxHost);
    });
  }

  function setExpandedScale(next, pointer = null) {
    if (expanded?.kind !== "diagram" || !lightboxHost) return;
    if (!expandedSvg?.isConnected) return;
    const scale = applySvgZoom(lightboxHost, expandedSvg, expanded.natW, expanded.natH, next, expanded.scale, pointer);
    expanded = { ...expanded, scale };
  }

  function onLightboxWheel(e) {
    if (!e.ctrlKey || !expanded) return;
    e.preventDefault();
    e.stopPropagation();
    if (expanded.kind === "table") { onZoom(e.deltaY < 0 ? 1 : -1); return; }
    setExpandedScale(stepDiagramZoom(expanded.scale, e.deltaY < 0 ? 1 : -1), { x: e.clientX, y: e.clientY });
  }

  /** Lazy-loads Mermaid only when the document has mermaid blocks; never calls bindFunctions. */
  async function renderMermaid(gen) {
    if (!article) return;
    const blocks = [...article.querySelectorAll(".mermaid-block")].slice(0, MAX_MERMAID);
    if (!blocks.length) return;
    const isLight = document.documentElement.dataset.light === "1";
    const config = mermaidConfig(themeTokens(), isLight);
    if (isFromAgent) {
      const frame = await openDiagramFrame(config).catch(() => null);
      if (!frame) {
        if (gen === renderGen) for (const block of blocks) explain(block, t("No se pudo renderizar el diagrama Mermaid"));
        return;
      }
      await drawBlocks(gen, blocks, frame.draw);
      return frame.close();
    }

    let mermaid;
    try {
      ({ default: mermaid } = await import("mermaid"));
    } catch {
      return;
    }
    if (gen !== renderGen) return;

    // Mermaid measures labels while rendering: with the web font still loading (always the case
    // in a browser's first paint) boxes come out sized for the fallback and clip the text.
    await document.fonts?.ready;
    if (gen !== renderGen) return;
    mermaid.initialize(config);
    await drawBlocks(gen, blocks, async (id, source) => (await mermaid.render(id, source)).svg);
  }

  function explain(block, text) {
    block.querySelector(".mermaid-err")?.remove();
    const note = document.createElement("p");
    note.className = "mermaid-err";
    note.textContent = text;
    block.appendChild(note);
  }

  async function drawBlocks(gen, blocks, draw) {
    for (const block of blocks) {
      if (gen !== renderGen) return;
      const raw = block.dataset.source ?? block.querySelector("code")?.textContent ?? "";
      block.dataset.source = raw;
      block.querySelector(".mermaid-err")?.remove();

      if (raw.length > MAX_MERMAID_CHARS) {
        explain(block, t("Diagrama demasiado grande para renderizar"));
        continue;
      }

      const id = `capy-mmd-${++mermaidSeq}`;
      try {
        const svg = await draw(id, raw);
        if (gen !== renderGen) return;
        if (isFromAgent && !loadsNothing(svg)) explain(block, t("Este diagrama podría cargar algo de la red, así que se muestra como código"));
        else mountMermaidInteractive(block, svg);
      } catch {
        document.getElementById(id)?.remove();
        document.getElementById(`d${id}`)?.remove();
        explain(block, t("No se pudo renderizar el diagrama Mermaid"));
      }
    }
  }

  async function enhance() {
    const gen = ++renderGen;
    await tick();
    frameTables(article, { title: t("Expandir tabla") });
    syncTables(article);
    loadImages();
    if (gen !== renderGen) return;
    enhanceCodeBlocks(gen);
    renderMermaid(gen);
  }

  async function load({ forceRead = true, keep = false } = {}) {
    const req = ++loadGen;
    try {
      let text = lastText;
      if (forceRead || text === null) {
        const file = await invoke("file_read", { path, host: remoteHost });
        if (req !== loadGen) return LOAD.superseded;
        text = file.text;
        lastText = text;
        isEmpty = !text.trim();
      }
      if (mode === "github") {
        loading = true;
        error = "";
        try {
          const [res] = await Promise.all([
            invoke("gh_render_markdown", { text, path, host: remoteHost }),
            ensureGithubCss(),
          ]);
          if (req !== loadGen) return LOAD.superseded;
          html = sanitizeGithubHtml(res.html);
          error = "";
        } finally {
          if (req === loadGen) loading = false;
        }
      } else {
        loading = false;
        html = renderMarkdown(text, { alertLabels: alertLabels(), backLabel: t("Volver"), hasProperties: !isBare });
        error = "";
      }
      await enhance();
      if (req !== loadGen) return LOAD.superseded;
      restorePosition();
      onTitles(titles().map((title) => ({ text: title.textContent.trim(), level: Number(title.tagName[1]) })));
      return LOAD.ok;
    } catch (e) {
      if (req !== loadGen) return LOAD.superseded;
      // A failed reload keeps what was shown; the shell's banner says it is outdated.
      if (keep && html) {
        loading = false;
        return LOAD.failed;
      }
      loading = false;
      error = String(e?.message ?? e?.kind ?? e);
      return LOAD.error;
    }
  }

  /** Brings back the saved position once the first render is in, and keeps it while Mermaid/images settle. */
  function restorePosition() {
    if (!pendingAnchor || !scrollEl || !article) return;
    const anchor = pendingAnchor;
    pendingAnchor = null;
    restorer = createRestorer(scrollEl, () => applyAnchor(scrollEl, article, anchor), { observe: article });
    restorer.apply();
  }

  function trackScroll() {
    // While restoring, the saved anchor stays the position (a clamped, half-rendered scroll is not).
    if (!restorer?.active) tracker?.update();
  }

  function saveView() {
    const view = tracker?.anchor ?? null;
    if (view && !sameView(view, savedView)) onViewState(view);
  }

  function toggleGithub() {
    mode = mode === "github" ? "local" : "github";
    // Through the shell's tracker, so a success clears a stale banner left by a failed render.
    shell?.refresh({ keep: false });
  }

  $effect(() => {
    void themeTick;
    void tokenColors;
    void tableCells;
    if (mode === "github") ensureGithubCss();
    if (!html || !article) return;
    const gen = ++renderGen;
    frameTables(article, { title: t("Expandir tabla") });
    untrack(() => syncTables(article));
    if (expanded?.kind === "table" && expanded.index >= 0) untrack(() => applyTableState(expanded.index));
    loadImages();
    enhanceCodeBlocks(gen);
    renderMermaid(gen);
  });

  async function copyCode(btn) {
    const block = btn.closest(".code-block");
    const text = block?.dataset.source ?? block?.querySelector("code")?.textContent ?? block?.querySelector("pre")?.textContent ?? "";
    if (!text) return;
    try {
      await writeText(text);
    } catch {
      await navigator.clipboard?.writeText(text).catch(() => {});
    }
    btn.textContent = t("Copiado");
    btn.classList.add("copied");
    setTimeout(() => {
      btn.textContent = t("Copiar");
      btn.classList.remove("copied");
    }, 1500);
  }

  function scrollToAnchor(rawId) {
    restorer?.stop();
    const id = decodeURIComponent(rawId);
    const lower = id.toLowerCase();
    const byId = article.querySelector(`[id="${CSS.escape(id)}"], [id="${CSS.escape(lower)}"]`);
    if (byId) { byId.scrollIntoView({ behavior: "smooth", block: "start" }); return; }
    const slug = slugifyHeading(id);
    const heading = [...article.querySelectorAll("h1,h2,h3,h4,h5,h6")].find((h) => slugifyHeading(h.textContent) === slug);
    heading?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  const titles = () => [...article.querySelectorAll("h1,h2,h3,h4,h5,h6")];
  /** One of the titles of `onTitles`, by its place. */
  export const goToTitle = (index) => titles()[index]?.scrollIntoView({ behavior: "smooth", block: "start" });

  function onMouseDown(e) {
    if (startColumnDrag(e)) return;
    downAt = { x: e.clientX, y: e.clientY };
    if (e.detail > 1) {
      clearTimeout(expandTimer);
      expandTimer = null;
    }
  }

  function onClick(e) {
    if (suppressTableClick) {
      suppressTableClick = false;
      e.preventDefault();
      if (!linkOf(e) && !e.target.closest("button")) maybeExpand(e, true);
      return;
    }
    const copyBtn = e.target.closest("button.copy-btn");
    if (copyBtn) {
      e.preventDefault();
      copyCode(copyBtn);
      return;
    }
    if (e.target.closest(".col-resize")) return;
    const wrapBtn = e.target.closest("button.md-wrap-btn");
    if (wrapBtn) {
      e.preventDefault();
      const table = wrapBtn.closest(".table-frame")?.querySelector(".table-wrap > table");
      const index = Number(table?.dataset.tableIndex ?? -1);
      if (index >= 0) toggleTableWrap(index);
      return;
    }
    const expandBtn = e.target.closest("button.md-expand-btn");
    if (expandBtn) {
      e.preventDefault();
      const table = expandBtn.closest(".table-frame")?.querySelector("table");
      if (table) openTable(table);
      return;
    }
    const link = linkOf(e);
    if (!link) {
      maybeExpand(e);
      return;
    }
    followLink(e, link);
  }

  /** Plain click on a table or diagram opens it full window, after the double-click window. */
  function maybeExpand(e, suppressed = false) {
    clearTimeout(expandTimer);
    expandTimer = null;
    const target = expandTargetOf(e.target, article);
    if (!target) return;
    const ok = shouldExpandAfterPointer({
      downAt,
      upAt: { x: e.clientX, y: e.clientY },
      suppressed,
      button: e.button,
      detail: e.detail,
      selection: hasSelection(window.getSelection()),
      blocked: isExpandBlocked(e.target, article),
      modifier: e.ctrlKey || e.metaKey || e.shiftKey || e.altKey,
      defaultPrevented: e.defaultPrevented,
    });
    if (!ok) return;
    expandTimer = setTimeout(() => {
      expandTimer = null;
      if (!hasSelection(window.getSelection())) openExpandTarget(target);
    }, EXPAND_CLICK_DELAY_MS);
  }

  /** Links inside the expanded table close it first, so what they open (or scroll to) is visible. */
  function onExpandedClick(e) {
    if (suppressTableClick) {
      suppressTableClick = false;
      e.preventDefault();
      return;
    }
    const link = linkOf(e);
    if (!link) return;
    closeExpanded();
    followLink(e, link);
  }

  /** Keeps Tab inside the expanded view (it is aria-modal; the panels behind are hidden). */
  function trapExpandedFocus(e) {
    if (e.key !== "Tab" || !expanded) return;
    const box = e.currentTarget;
    const focusables = [...box.querySelectorAll('button, a[href], input, select, textarea, [tabindex]:not([tabindex="-1"])')]
      .filter((el) => !el.disabled);
    const next = focusTrapTarget(focusables, document.activeElement, e.shiftKey);
    if (!next) return;
    e.preventDefault();
    next.focus();
  }

  function followLink(e, link) {
    // The page of capy itself never goes anywhere.
    e.preventDefault();
    if (hasSelection(window.getSelection())) return;
    const href = link.getAttribute("href");
    if (href.startsWith("#")) {
      scrollToAnchor(href.slice(1));
      return;
    }
    if (/^https?:/i.test(href)) {
      openLink(secureLink(href)).catch((err) => onNotice(String(err)));
      return;
    }
    const local = resolveRelative(path, href);
    if (local) onOpenPath(local);
  }

  function runFind({ preserveIndex = false, scroll = true } = {}) {
    clearTimeout(findTimer);
    findTimer = null;
    if (!article) return;
    const res = applyHighlights(article, findQuery, { caseSensitive: findCase });
    findGroups = res.groups;
    findTotal = res.total;
    findTruncated = res.truncated;
    findSettled = true;
    if (res.total === 0) {
      findIndex = -1;
      return;
    }
    findIndex = preserveIndex && findIndex >= 0 ? Math.min(findIndex, res.total - 1) : 0;
    if (scroll) restorer?.stop(); // A jump to a match is the user's position now.
    activateMatch(findGroups, -1, findIndex, { scroll });
  }

  function scheduleFind() {
    clearTimeout(findTimer);
    findTimer = null;
    if (!findQuery) {
      findTotal = 0;
      findIndex = -1;
      findTruncated = false;
      findSettled = false;
      findGroups = [];
      clearHighlights(article);
      return;
    }
    findTimer = setTimeout(() => runFind(), FIND_DEBOUNCE_MS);
  }

  function stepFind(delta) {
    if (findTimer) {
      runFind();
      return;
    }
    if (!findTotal) return;
    restorer?.stop();
    const next = stepMatchIndex(findIndex, findTotal, delta);
    activateMatch(findGroups, findIndex, next);
    findIndex = next;
  }

  async function openFind() {
    restorer?.stop();
    const wasOpen = findOpen;
    const selected = extractSelectionQuery(window.getSelection(), article);
    if (selected) findQuery = selected;
    findOpen = true;
    await tick();
    findInput?.focus();
    findInput?.select();
    if (findQuery && (!wasOpen || Boolean(selected))) runFind();
  }

  function closeFind() {
    clearTimeout(findTimer);
    findTimer = null;
    findOpen = false;
    findTotal = 0;
    findIndex = -1;
    findTruncated = false;
    findSettled = false;
    findGroups = [];
    clearHighlights(article);
    scrollEl?.focus();
  }

  function toggleFindCase() {
    findCase = !findCase;
    runFind();
    findInput?.focus();
  }

  function onFindKeyDown(e) {
    if (e.key === "Enter") {
      e.preventDefault();
      if (findTimer) runFind();
      else if (findTotal > 0) stepFind(e.shiftKey ? -1 : 1);
      else if (findQuery) runFind();
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeFind();
    }
  }

  function isBlockedKeyContext(target) {
    if (document.querySelector('[role="dialog"], [role="alertdialog"], .palette')) return true;
    if (!target || target === findInput) return false;
    return Boolean(target.closest?.('input, textarea, select, [contenteditable=""], [contenteditable="true"]'));
  }

  function onWindowKeyDown(e) {
    if (e.defaultPrevented) return;
    if (e.key === "Escape") {
      if (expanded) {
        e.preventDefault();
        closeExpanded();
        return;
      }
      if (focused && findOpen && !isBlockedKeyContext(e.target)) {
        e.preventDefault();
        closeFind();
      }
      return;
    }
    if (!focused || expanded || isBlockedKeyContext(e.target)) return;
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.code === "KeyF") {
      e.preventDefault();
      e.stopPropagation();
      openFind();
      return;
    }
    if (findOpen && e.code === "F3") {
      e.preventDefault();
      e.stopPropagation();
      stepFind(e.shiftKey ? -1 : 1);
    }
  }

  function onExpandedKeyDown(e) {
    trapExpandedFocus(e);
    if (!e.defaultPrevented) onKeyDown(e);
  }

  function onKeyDown(e) {
    if (handleColumnResizeKey(e)) return;
    if (e.key === "Escape" && expanded) {
      e.preventDefault();
      e.stopPropagation();
      closeExpanded();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.code === "KeyA") {
      e.preventDefault();
      selectAllContents(expanded ? (expanded.kind === "table" ? tableHost : lightboxHost) : article);
    }
  }

  function refitFittedTables() {
    if (!article) return;
    const refit = (table) => {
      const index = Number(table.dataset.tableIndex ?? -1);
      if (index < 0) return;
      const state = getTableState(index);
      if (effectiveWrap(index) !== "truncate" || hasFixedWidths(state.colWidths)) return;
      applyTableColumnWidths(table, fittedTruncateWidths(table));
    };
    for (const table of topLevelTables(article)) refit(table);
    if (expanded?.kind === "table" && tableHost) {
      for (const table of topLevelTables(tableHost)) refit(table);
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
    if (scrollEl) resizeObserver.observe(scrollEl);
  }

  onMount(() => {
    tracker = createAnchorTracker(scrollEl, article, pendingAnchor);
    scrollEl?.addEventListener("scroll", trackScroll, { passive: true });
    document.addEventListener("selectionchange", trackTableCursor);
    startResizeObserver();
  });

  onDestroy(() => {
    diagramObserver?.disconnect();
    saveView();
    restorer?.stop();
    tracker?.stop();
    document.removeEventListener("selectionchange", trackTableCursor);
    resizeObserver?.disconnect();
    resizeObserver = null;
    if (resizeFrame) cancelAnimationFrame(resizeFrame);
    resizeFrame = 0;
    renderGen++;
    loadGen++;
    clearTimeout(findTimer);
    clearTimeout(expandTimer);
    stopTableDrag?.();
    stopTableDrag = null;
    releaseImages();
  });
</script>

<svelte:window onkeydown={onWindowKeyDown} />

<ViewerShell
  {path}
  {relativePath}
  {remoteHost}
  {focused}
  bind:this={shell}
  onLoad={(options) => load({ forceRead: true, keep: true, ...options })}
  reloadDelay={mode === "github" ? GITHUB_DEBOUNCE_MS : 0}
  {zoom}
  {isBare}
  {onZoom}
  {onFocusRequest}
  {controls}
  info={mode === "github" ? (loading ? t("GitHub…") : t("GitHub")) : t("vista previa")}
>
  {#snippet actions()}
    <button
      type="button"
      class="find-btn"
      class:on={findOpen}
      title={t("Buscar en el documento (Ctrl+F)")}
      aria-label={t("Buscar en el documento (Ctrl+F)")}
      onclick={() => (findOpen ? closeFind() : openFind())}
    >
      <Icon name="search" size={12} />
    </button>
    <button
      type="button"
      class="gh-btn"
      class:on={mode === "github"}
      title={mode === "github" ? t("Volver a la vista previa local") : t("Vista previa con la API de GitHub")}
      onclick={toggleGithub}
    >
      <Icon name="globe" size={12} />
      <span class="lbl">{t("GitHub")}</span>
    </button>
    {#if mode === "github"}
      <button
        type="button"
        class="gh-btn minor"
        disabled={loading}
        title={t("Actualizar vista previa de GitHub")}
        aria-label={t("Actualizar vista previa de GitHub")}
        onclick={() => shell?.refresh({ keep: false })}
      >
        <Icon name="refresh" size={12} />
      </button>
    {/if}
  {/snippet}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_static_element_interactions, a11y_mouse_events_have_key_events -->
  <div class="scroll" class:gh-mode={mode === "github"} style="--md-zoom:{zoom}" tabindex="-1" bind:this={scrollEl} onmousedown={onMouseDown} onclick={onClick} ondblclick={onTableDoubleClick} onkeydown={onKeyDown} onmouseover={handleTableTooltipHover} onmouseout={handleTableTooltipHover} oncopy={clearTableTooltips}>
    {#if error}<p class="error">{error}</p>{/if}
    {#if isEmpty && !isBare && !error}<p class="blank">{t("Este archivo está vacío. Para escribir en él, pulsa «Raw» arriba en el panel; si es angosto, «Ver texto (raw)» en el menú «⋯».")}</p>{/if}
    <article class={mode === "github" ? "markdown-body" : "md"} class:bare={isBare} bind:this={article}>{@html html}</article>
  </div>
  {#if findOpen}
    <div class="md-find" role="search" aria-label={t("Buscar en el documento")}>
      <input
        type="text"
        bind:this={findInput}
        bind:value={findQuery}
        oninput={scheduleFind}
        onkeydown={onFindKeyDown}
        placeholder={t("Buscar en el documento")}
        spellcheck="false"
      />
      {#if findQuery && findSettled}
        <span class="md-find-count" class:empty={findTotal === 0}>
          {findTotal > 0 ? `${findIndex + 1} / ${findTotal}${findTruncated ? "+" : ""}` : "0 / 0"}
        </span>
      {/if}
      <button
        type="button"
        class="md-find-opt"
        class:on={findCase}
        title={t("Distinguir mayúsculas")}
        aria-label={t("Distinguir mayúsculas")}
        aria-pressed={findCase}
        onclick={toggleFindCase}
      >Aa</button>
      <button
        type="button"
        disabled={findTotal === 0}
        title={t("Coincidencia anterior (Shift+Enter)")}
        aria-label={t("Coincidencia anterior (Shift+Enter)")}
        onclick={() => stepFind(-1)}
      ><Icon name="up" size={12} /></button>
      <button
        type="button"
        disabled={findTotal === 0}
        title={t("Siguiente coincidencia (Enter)")}
        aria-label={t("Siguiente coincidencia (Enter)")}
        onclick={() => stepFind(1)}
      ><Icon name="down" size={12} /></button>
      <button
        type="button"
        title={t("Cerrar (Esc)")}
        aria-label={t("Cerrar (Esc)")}
        onclick={closeFind}
      ><Icon name="close" size={12} /></button>
    </div>
  {/if}
  {#if expanded}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_mouse_events_have_key_events -->
    <div
      class="md-expand"
      role="dialog"
      aria-modal="true"
      aria-label={expanded.kind === "table" ? t("Tabla") : t("Diagrama")}
      tabindex="-1"
      use:portal
      onmousedown={onExpandedMouseDown}
      ondblclick={onTableDoubleClick}
      onkeydown={onExpandedKeyDown}
      onmouseover={handleTableTooltipHover}
      onmouseout={handleTableTooltipHover}
      oncopy={clearTableTooltips}
    >
      <div class="md-expand-bar">
        {#if expanded.kind === "diagram"}
          <button type="button" title={t("Alejar")} aria-label={t("Alejar")} onclick={() => setExpandedScale(stepDiagramZoom(expanded.scale, -1))}><Icon name="zoomOut" size={14} /></button>
          <button type="button" class="mmd-pct" title={t("Tamaño real (100%)")} onclick={() => setExpandedScale(1)}>{Math.round(expanded.scale * 100)}%</button>
          <button type="button" title={t("Acercar")} aria-label={t("Acercar")} onclick={() => setExpandedScale(stepDiagramZoom(expanded.scale, 1))}><Icon name="zoomIn" size={14} /></button>
          <button type="button" onclick={() => setExpandedScale(fitDiagramZoom(expanded.natW, Math.max(300, (lightboxHost?.clientWidth ?? 800) - 48)))}>{t("Ajustar")}</button>
        {:else}
          <span class="md-expand-title">{relativePath}</span>
          <button
            type="button"
            class="md-wrap-btn"
            title={wrapTitle(effectiveWrap(expanded.index))}
            onclick={() => toggleTableWrap(expanded.index)}
          >{wrapLabel(effectiveWrap(expanded.index))}</button>
        {/if}
        <span class="mmd-spacer"></span>
        <button type="button" bind:this={expandCloseBtn} title={t("Cerrar (Esc)")} aria-label={t("Cerrar (Esc)")} onclick={closeExpanded}><Icon name="close" size={14} /></button>
      </div>
      {#if expanded.kind === "diagram"}
        <div class="md-expand-body diagram" bind:this={lightboxHost} onwheel={onLightboxWheel}></div>
      {:else}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          class="md-expand-body table"
          class:markdown-body={mode === "github"}
          class:truncate={expanded.kind === "table" && effectiveWrap(expanded.index) === "truncate"}
          class:wrap={expanded.kind === "table" && effectiveWrap(expanded.index) !== "truncate"}
          style="--md-zoom:{zoom}"
          onwheel={onLightboxWheel}
          onclick={onExpandedClick}
        >
          <div class="md-expanded" class:md={mode !== "github"} bind:this={tableHost}></div>
        </div>
      {/if}
    </div>
  {/if}
</ViewerShell>

<style>
  /* A size container so wide tables can measure the whole panel (cqw) and break out of the prose column. */
  .scroll { position: absolute; inset: 0; overflow: auto; outline: none; container: md-scroll / inline-size; }
  .md {
    max-width: 860px;
    margin: 0 auto;
    padding: 16px 32px 48px;
    line-height: 1.65;
    font-size: calc(14px * var(--md-zoom, 1));
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }
  .md :global(::selection) { background: color-mix(in srgb, var(--accent) 30%, transparent); }

  /* Headings */
  .md :global(h1), .md :global(h2), .md :global(h3), .md :global(h4), .md :global(h5), .md :global(h6) {
    margin: 1.35em 0 0.55em;
    font-weight: 600;
    line-height: 1.3;
    color: var(--fg);
  }
  .md :global(h1:first-child), .md :global(h2:first-child) { margin-top: 0.2em; }
  .md :global(h1), .md :global(h2) { border-bottom: 1px solid var(--border); padding-bottom: 0.3em; }
  .md :global(h1) { font-size: 1.85em; }
  .md :global(h2) { font-size: 1.4em; }
  .md :global(h3) { font-size: 1.18em; }
  .md :global(h4) { font-size: 1em; }
  .md :global(h5) { font-size: 0.9em; color: var(--fg-muted); }
  .md :global(h6) { font-size: 0.85em; color: var(--fg-muted); }

  /* Paragraphs, lists, quotes, rules */
  .md :global(p) { margin: 0.75em 0; }
  .md :global(ul), .md :global(ol) { margin: 0.65em 0; padding-left: 1.6em; }
  .md :global(li) { margin: 0.25em 0; }
  .md :global(li > p) { margin: 0.3em 0; }
  .md :global(ul.task-list) { list-style: none; padding-left: 0.4em; }
  .md :global(li.task-item) { display: flex; align-items: baseline; gap: 0.55em; }
  .md :global(li.task-item > input[type="checkbox"]) { accent-color: var(--accent); margin: 0; flex-shrink: 0; transform: translateY(1px); }
  .md :global(a) { color: var(--accent-text, var(--accent)); text-decoration: none; cursor: pointer; }
  .md :global(a:hover) { text-decoration: underline; }
  .md :global(blockquote) {
    margin: 0.9em 0;
    padding: 0.35em 1em;
    border-left: 3px solid var(--border);
    color: var(--fg-muted);
    background: color-mix(in srgb, var(--fg) 3%, transparent);
    border-radius: 0 var(--radius-ctl) var(--radius-ctl) 0;
  }
  .md :global(blockquote > :first-child) { margin-top: 0; }
  .md :global(blockquote > :last-child) { margin-bottom: 0; }
  .md :global(hr) { border: 0; border-top: 1px solid var(--border); margin: 1.5em 0; }

  /* GitHub-style alerts */
  .md :global(.md-alert) {
    margin: 1em 0;
    padding: 0.75em 1em;
    border-left: 3px solid var(--accent);
    border-radius: 0 var(--radius-ctl) var(--radius-ctl) 0;
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .md :global(.md-alert > :last-child) { margin-bottom: 0; }
  .md :global(.md-alert-title) { margin: 0 0 0.4em; font-weight: 600; font-size: 0.9em; color: var(--accent); }
  .md :global(.md-alert-tip) { border-left-color: var(--success); background: color-mix(in srgb, var(--success) 8%, transparent); }
  .md :global(.md-alert-tip .md-alert-title) { color: var(--success); }
  .md :global(.md-alert-warning) { border-left-color: var(--warning); background: color-mix(in srgb, var(--warning) 9%, transparent); }
  .md :global(.md-alert-warning .md-alert-title) { color: var(--warning); }
  .md :global(.md-alert-caution) { border-left-color: var(--danger); background: color-mix(in srgb, var(--danger) 9%, transparent); }
  .md :global(.md-alert-caution .md-alert-title) { color: var(--danger); }

  .gh-btn { display: inline-flex; align-items: center; gap: 4px; }
  .scroll.gh-mode { background: #0d1117; }
  :global(html[data-light="1"]) .scroll.gh-mode { background: #ffffff; }
  .scroll.gh-mode :global(.markdown-body) {
    box-sizing: border-box;
    max-width: 1012px;
    margin: 0 auto;
    padding: 32px 40px 64px;
    font-size: calc(16px * var(--md-zoom, 1));
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }
  .scroll.gh-mode :global(.markdown-body .code-block) { position: relative; }
  .scroll.gh-mode :global(.markdown-body .code-toolbar) {
    position: absolute;
    top: 6px;
    right: 8px;
    display: flex;
    align-items: center;
    gap: 6px;
    opacity: 0;
    transition: opacity var(--ease);
    user-select: none;
    -webkit-user-select: none;
  }
  .scroll.gh-mode :global(.markdown-body .code-block:hover .code-toolbar),
  .scroll.gh-mode :global(.markdown-body .code-block:focus-within .code-toolbar) { opacity: 1; }
  .scroll.gh-mode :global(.markdown-body .code-lang) { font-size: 11px; opacity: 0.65; }
  .scroll.gh-mode :global(.markdown-body .copy-btn) {
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: 11px;
    padding: 2px 8px;
    cursor: pointer;
  }

  /* Inline code & code blocks */
  .md :global(code) {
    font-family: var(--font-mono);
    font-size: 0.9em;
    padding: 0.12em 0.35em;
    border-radius: var(--radius-chip);
    background: color-mix(in srgb, var(--fg) 9%, transparent);
    overflow-wrap: break-word;
  }
  .md :global(.code-block) { position: relative; margin: 0.9em 0; }
  .md :global(.front-matter code) { white-space: pre-wrap; }
  .md :global(.code-toolbar) {
    position: absolute;
    top: 6px;
    right: 8px;
    display: flex;
    align-items: center;
    gap: 6px;
    opacity: 0;
    transition: opacity var(--ease);
    user-select: none;
    -webkit-user-select: none;
  }
  .md :global(.code-block:hover .code-toolbar),
  .md :global(.code-block:focus-within .code-toolbar) { opacity: 1; }
  .md :global(.code-lang) {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--fg-faint);
    text-transform: lowercase;
    padding: 1px 4px;
  }
  .md :global(.copy-btn) {
    border: 1px solid var(--border);
    border-radius: var(--radius-chip);
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: 11px;
    padding: 2px 8px;
    cursor: pointer;
    transition: background var(--ease), color var(--ease), border-color var(--ease);
  }
  .md :global(.copy-btn:hover) { background: var(--bg-selected); color: var(--fg); }
  .md :global(.copy-btn.copied) { color: var(--success); border-color: var(--success); }
  .md :global(pre) {
    margin: 0;
    padding: 12px 14px;
    border-radius: var(--radius-card);
    border: 1px solid var(--line);
    background: color-mix(in srgb, var(--fg) 5%, var(--bg));
    overflow: auto;
    line-height: 1.5;
  }
  .md :global(pre code) { padding: 0; background: none; font-size: 0.88em; }

  /* Mermaid diagrams */
  .md :global(.mermaid-block) {
    position: relative;
    margin: 1em 0;
    padding: 12px;
    border-radius: var(--radius-card);
    border: 1px solid var(--line);
    background: color-mix(in srgb, var(--fg) 4%, var(--bg));
  }
  .md :global(.mermaid-block pre) { border: 0; background: none; padding: 0; }
  .md :global(.mmd-toolbar) {
    position: absolute;
    top: 8px;
    right: 8px;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius-ctl);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    opacity: 0.72;
    transition: opacity var(--ease);
    user-select: none;
    -webkit-user-select: none;
  }
  .md :global(.mermaid-block:hover .mmd-toolbar) { opacity: 1; }
  /* Next to a terminal the diagram is narrow: its bar only covers it when it is wanted. */
  .md.bare :global(.mmd-toolbar) { max-width: calc(100% - 16px); flex-wrap: wrap; justify-content: flex-end; opacity: 0; }
  .md.bare :global(.mermaid-block:is(:hover, :focus-within) .mmd-toolbar) { opacity: 1; }
  .md.bare :global(.mermaid-block) { container-type: inline-size; }
  @container (max-width: 240px) {
    .md.bare :global(.mmd-toolbar button:not(:last-child)) { display: none; }
  }
  .md :global(.mmd-toolbar button), .md-expand-bar button {
    border: 0;
    border-radius: var(--radius-chip);
    background: none;
    color: var(--fg-muted);
    font: inherit;
    font-size: 11px;
    padding: 2px 6px;
    cursor: pointer;
    font-variant-numeric: tabular-nums;
    transition: background var(--ease), color var(--ease);
  }
  .md :global(.mmd-toolbar button:hover), .md-expand-bar button:hover { background: var(--bg-hover); color: var(--fg); }
  .md :global(.mmd-toolbar .mmd-pct), .md-expand-bar .mmd-pct { min-width: 42px; color: var(--fg); }
  .md :global(.mmd-viewport) { overflow: auto; max-height: calc(var(--app-h, 100vh) * 0.75); cursor: grab; padding-top: 4px; }
  .md :global(.mmd-viewport.panning), .md-expand-body:global(.panning) { cursor: grabbing; user-select: none; -webkit-user-select: none; }
  .md :global(.mermaid-err) { margin: 8px 0 0; font-size: 0.85em; color: var(--warning); }

  /* Expanded table/diagram: covers the whole window (portaled to <body>), above floating panels and
     pets (≤ 28) but below the palette, confirmations and every other dialog (≥ 50). */
  .md-expand {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--fg);
    font-family: var(--font-ui);
    outline: none;
  }
  .md-expand-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-raised);
    flex-shrink: 0;
  }
  .md-expand-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    color: var(--fg-muted);
  }
  .mmd-spacer { flex: 1; }
  .md-expand-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 24px;
    user-select: text;
    -webkit-user-select: text;
  }
  .md-expand-body.diagram { cursor: grab; }
  .md-expand-body.table { padding: 0 24px 24px; }
  .md-expand-body.table.markdown-body { font-size: calc(16px * var(--md-zoom, 1)); }
  .md-expand-body .md-expanded {
    max-width: none;
    width: max-content;
    min-width: 100%;
    box-sizing: border-box;
    margin: 0;
    padding: 0;
  }
  .md-expand-body .md-expanded :global(table) { display: table; width: max-content; min-width: 100%; max-width: none; margin: 0; }
  .md-expand-body.table.truncate .md-expanded,
  .md-expand-body.table.wrap .md-expanded { width: 100%; min-width: 0; max-width: 100%; }
  .md-expand-body.table.truncate .md-expanded :global(table.cells-truncate) { table-layout: fixed; width: 100%; min-width: 0; max-width: 100%; }
  .md-expand-body .md-expanded :global(thead th) { position: sticky; top: 0; z-index: 1; }
  .md-expand-body .md.md-expanded :global(thead th) { background: color-mix(in srgb, var(--fg) 6%, var(--bg)); box-shadow: inset 0 -1px 0 var(--border); }
  .md-expand-body.markdown-body .md-expanded :global(thead th) { background-color: inherit; }

  /* Tables */
  /* Tables that are direct children of the document leave the prose column (`.table-bleed`, added
     by frameTables()): the bleed spans the panel minus a 16px gutter and centers the table with flex
     (layout, no transform, so no half-pixel blur); narrow tables keep the column width. Nested
     tables (lists, quotes, alerts) stay in their box and scroll horizontally. */
  .md { --md-col: min(860px, 100cqw - 64px); }
  .scroll.gh-mode :global(.markdown-body) { --md-col: min(932px, 100cqw - 80px); }
  .scroll :global(.table-bleed) {
    display: flex;
    justify-content: center;
    margin: 1em calc(50% - 50cqw + 16px);
  }
  .scroll.gh-mode :global(.markdown-body .table-bleed) { margin-top: 0; margin-bottom: 1rem; }
  .scroll :global(.table-frame) { position: relative; margin: 0 0 1em; padding-top: 24px; }
  .scroll.gh-mode :global(.markdown-body .table-frame) { margin: 0 0 1rem; }
  .scroll :global(.table-bleed > .table-frame) {
    flex: 0 1 auto;
    box-sizing: border-box;
    width: max-content;
    min-width: min(var(--md-col), 100%);
    max-width: 100%;
    margin: 0;
  }
  .scroll :global(.table-wrap) { margin: 0; overflow-x: auto; }
  .scroll.gh-mode :global(.markdown-body .table-wrap table) { display: table; max-width: none; margin: 0; }
  .scroll :global(.md-table-toolbar) {
    position: absolute;
    top: 0;
    right: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 4px;
    opacity: 0;
    transition: opacity var(--ease);
    user-select: none;
    -webkit-user-select: none;
  }
  .scroll :global(.table-frame:hover .md-table-toolbar),
  .scroll :global(.md-table-toolbar:focus-within) { opacity: 1; }
  .scroll :global(.md-table-toolbar button) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 22px;
    padding: 0 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius-ctl);
    background: var(--bg-raised);
    color: var(--fg-muted);
    box-shadow: var(--shadow-pop);
    font: inherit;
    font-size: 11px;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
    transition: background var(--ease), color var(--ease), border-color var(--ease);
  }
  .scroll :global(.md-expand-btn) { min-width: 22px; padding: 0 4px; }
  .scroll :global(.md-table-toolbar button:hover),
  .scroll :global(.md-table-toolbar button:focus-visible) { background: var(--bg-hover); color: var(--fg); }
  .scroll :global(.md-table-toolbar button:focus-visible) { border-color: var(--accent); outline: none; }
  .md :global(table) { border-collapse: collapse; width: max-content; min-width: 100%; }
  .md :global(th), .md :global(td) { border: 1px solid var(--border); padding: 6px 10px; }
  .md :global(thead th) { background: color-mix(in srgb, var(--fg) 6%, transparent); font-weight: 600; text-align: left; }
  .md :global(tbody tr:nth-child(2n)) { background: color-mix(in srgb, var(--fg) 2.5%, transparent); }

  /* Resizable columns, truncation, wrapping and handles (viewers/tableDom.js) */
  .scroll :global(table th), .scroll :global(table td),
  .md-expand-body :global(table th), .md-expand-body :global(table td) { position: relative; }
  .scroll :global(table.table-resized), .md-expand-body :global(table.table-resized) { min-width: 0; }
  .md-expand-body .md-expanded :global(table.table-resized) { min-width: 0; width: auto; }
  .scroll :global(table.cells-wrap:not(.table-resized)),
  .md-expand-body :global(table.cells-wrap:not(.table-resized)) {
    width: 100%;
    max-width: 100%;
    min-width: 0;
  }
  .scroll :global(table.cells-wrap th), .scroll :global(table.cells-wrap td),
  .md-expand-body :global(table.cells-wrap th), .md-expand-body :global(table.cells-wrap td) {
    min-width: 5em;
    word-break: normal;
    overflow-wrap: break-word;
  }
  .scroll :global(table.cells-truncate),
  .md-expand-body :global(table.cells-truncate),
  .md-expand-body.table.truncate .md-expanded :global(table.cells-truncate) {
    table-layout: fixed;
    width: 100%;
    min-width: 0;
    max-width: 100%;
  }
  .scroll :global(table.cells-truncate th), .scroll :global(table.cells-truncate td),
  .md-expand-body :global(table.cells-truncate th), .md-expand-body :global(table.cells-truncate td) {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .scroll :global(.col-resize), .md-expand-body :global(.col-resize) {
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
  .scroll :global(.col-resize::after), .md-expand-body :global(.col-resize::after) {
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
  .scroll :global(th:hover > .col-resize::after), .scroll :global(td:hover > .col-resize::after),
  .scroll :global(.col-resize:hover::after), .scroll :global(.col-resize:focus-visible::after),
  .scroll :global(.col-resize.kbd-focus::after),
  .scroll :global(.col-resize:active::after),
  .md-expand-body :global(th:hover > .col-resize::after), .md-expand-body :global(td:hover > .col-resize::after),
  .md-expand-body :global(.col-resize:hover::after), .md-expand-body :global(.col-resize:focus-visible::after),
  .md-expand-body :global(.col-resize.kbd-focus::after),
  .md-expand-body :global(.col-resize:active::after) { opacity: 1; }
  .scroll :global(table.table-measure-clone),
  .md-expand-body :global(table.table-measure-clone) {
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
  .scroll :global(table.table-measure-clone th), .scroll :global(table.table-measure-clone td),
  .md-expand-body :global(table.table-measure-clone th), .md-expand-body :global(table.table-measure-clone td) {
    white-space: nowrap;
    width: auto;
    max-width: none;
    min-width: 0;
    overflow: visible;
    text-overflow: clip;
  }

  /* Safe HTML elements (kbd, mark, details, images) */
  .md :global(kbd) {
    display: inline-block;
    padding: 1px 5px;
    font-family: var(--font-mono);
    font-size: 0.82em;
    line-height: 1.4;
    color: var(--fg);
    background: var(--bg-raised);
    border: 1px solid var(--border);
    border-bottom-width: 2px;
    border-radius: var(--radius-chip);
  }
  .md :global(mark) {
    background: color-mix(in srgb, var(--warning) 28%, transparent);
    color: var(--fg);
    padding: 0.05em 0.25em;
    border-radius: var(--radius-chip);
  }
  .md :global(details) {
    margin: 0.8em 0;
    padding: 0.5em 0.85em;
    border: 1px solid var(--line);
    border-radius: var(--radius-ctl);
    background: color-mix(in srgb, var(--fg) 2.5%, transparent);
  }
  .md :global(summary) { cursor: pointer; font-weight: 600; color: var(--fg); }
  .md :global(img) { max-width: 100%; border-radius: var(--radius-ctl); }

  /* Footnotes */
  .md :global(.fn-ref) { font-size: 0.8em; }
  .md :global(.footnotes) { margin-top: 2em; font-size: 0.88em; color: var(--fg-muted); }
  .md :global(.footnotes ol) { padding-left: 1.4em; }
  .md :global(.fn-back) { margin-left: 4px; text-decoration: none; }

  .error { color: var(--danger); padding: 12px; }
  .blank { color: var(--fg-muted); padding: 12px; }

  /* In-document search bar & match highlights */
  .find-btn { display: inline-flex; align-items: center; min-height: 20px; }
  .md-find {
    position: absolute;
    top: 8px;
    right: 16px;
    z-index: 10;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 3px;
    padding: 4px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-ctl);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    max-width: calc(100% - 32px);
  }
  .md-find input {
    flex: 1 1 190px;
    min-width: 60px;
    height: 22px;
    padding: 0 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-chip);
    background: var(--bg-card);
    color: var(--fg);
    font: inherit;
    font-size: 12px;
    outline: none;
    transition: border-color var(--ease);
  }
  .md-find input:focus { border-color: var(--accent); }
  .md-find-count {
    flex-shrink: 0;
    padding: 0 4px;
    text-align: right;
    font-size: 11px;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .md-find-count.empty { color: var(--danger); }
  .md-find button {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    height: 22px;
    min-width: 22px;
    padding: 0 4px;
    border: 1px solid transparent;
    border-radius: var(--radius-chip);
    background: none;
    color: var(--fg-muted);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    transition: background var(--ease), color var(--ease), border-color var(--ease);
  }
  .md-find button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .md-find button:disabled { opacity: 0.4; cursor: default; }
  .md-find .md-find-opt.on { background: var(--bg-selected); color: var(--fg); border-color: var(--line); }

  @container pane (max-width: 340px) {
    .md-find { right: 8px; max-width: calc(100% - 16px); }
  }

  .md :global(mark.md-find-hit),
  .scroll.gh-mode :global(.markdown-body mark.md-find-hit) {
    background: color-mix(in srgb, var(--warning) 35%, transparent);
    color: inherit;
    padding: 0;
    border-radius: var(--radius-chip);
  }
  .md :global(mark.md-find-hit.md-find-current),
  .scroll.gh-mode :global(.markdown-body mark.md-find-hit.md-find-current) {
    background: var(--accent);
    color: var(--accent-fg);
  }
</style>
