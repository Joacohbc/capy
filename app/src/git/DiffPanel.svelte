<script>
  import Icon from "@/lib/Icon.svelte";
  import { onDestroy, onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { EditorSelection, EditorState } from "@codemirror/state";
  import { EditorView } from "@codemirror/view";
  import { basicSetup } from "codemirror";
  import { cmTheme, languageFor } from "@/editor/cm.js";
  import { iconUrl, loadIcons } from "@/icons/icons.js";
  import { compareLabel, ensurePrCommits, hunkAt, overviewLine, overviewMarks, splitPath, splitRatio } from "@/git/model.js";
  import { compareTexts } from "@/git/compare.js";
  import { t } from "@/lib/i18n.js";

  let {
    panelId,
    root = "",
    remoteHost = null,
    path,
    orig = null,
    staged = false,
    compare = false,
    commit = null,
    short = "",
    baseRef = null,
    headRef = null,
    threeDot = true,
    prNumber = null,
    prUrl = "",
    inline = false,
    gitTick = 0,
    themeTick = 0,
    tokenColors = [],
    onFocusRequest = () => {},
    onOpenFile = () => {},
    onConfirm,
    onNotice = () => {},
    onInline = () => {},
    controls = null,
  } = $props();

  let host;
  let merge = null;
  let single = null;
  let data = $state(null);
  let error = $state("");
  let current = $state(0);
  let busy = $state(false);
  let iconSrc = $state(null);
  let language = null;
  let getChunks = null;
  let rulerFrame = 0;
  let marks = $state([]);
  let thumb = $state(null);
  let bodyEl;
  let ratio = 0.5;
  let handleLeft = $state(null);
  let resizeObserver = null;

  const name = $derived(splitPath(path).name);
  const readonly = $derived(compare || Boolean(commit) || Boolean(baseRef && headRef) || prNumber != null);
  const kindLabel = $derived(
    compare
      ? t("disco ↔ sin guardar")
      : prNumber != null
        ? `PR #${prNumber}`
        : baseRef && headRef
          ? compareLabel(baseRef, headRef, threeDot)
          : commit
            ? `${short}^ ↔ ${short}`
            : staged
              ? "HEAD ↔ staged"
              : t("staged ↔ trabajo"),
  );
  const refresh = $derived(gitTick);
  const themeRequest = $derived(themeTick);

  function sideExtensions(editable) {
    return [
      basicSetup,
      EditorState.readOnly.of(!editable),
      EditorView.editable.of(editable),
      cmTheme(true, tokenColors),
      language ?? [],
      EditorView.updateListener.of((u) => {
        if (u.selectionSet) trackCursor(u.state);
        if (u.docChanged || u.viewportChanged || u.geometryChanged) scheduleRuler();
      }),
      EditorView.domEventHandlers({ mousedown: () => onFocusRequest() }),
    ];
  }

  function modifiedView() {
    return merge ? merge.b : single;
  }

  function trackCursor(state) {
    if (!data?.hunks.length) return;
    const line = state.doc.lineAt(state.selection.main.head).number;
    current = Math.max(0, hunkAt(data.hunks, line));
  }

  function chunkLines(chunks) {
    const a = merge ? merge.a.state.doc : null;
    const b = modifiedView().state.doc;
    const docA = a ?? EditorState.create({ doc: data.original }).doc;
    const span = (doc, from, to) => {
      const first = doc.lineAt(from).number;
      return { from: first, lines: to > from ? doc.lineAt(Math.max(from, to - 1)).number - first + 1 : 0 };
    };
    return {
      totalA: docA.lines,
      totalB: b.lines,
      lines: chunks.map((c) => {
        const ra = span(docA, Math.min(c.fromA, docA.length), Math.min(c.toA, docA.length));
        const rb = span(b, Math.min(c.fromB, b.length), Math.min(c.toB, b.length));
        return { fromA: ra.from, linesA: ra.lines, fromB: rb.from, linesB: rb.lines };
      }),
    };
  }

  function updateRuler() {
    rulerFrame = 0;
    const view = modifiedView();
    if (!view || !getChunks) {
      marks = [];
      thumb = null;
      return;
    }
    const chunks = merge ? merge.chunks : (getChunks(view.state)?.chunks ?? []);
    const { totalA, totalB, lines } = chunkLines(chunks);
    marks = overviewMarks(lines, { totalA, totalB, inline: !merge });
    const ranges = view.visibleRanges;
    if (!ranges.length) {
      thumb = null;
      return;
    }
    const first = view.state.doc.lineAt(ranges[0].from).number;
    const last = view.state.doc.lineAt(ranges[ranges.length - 1].to).number;
    const total = Math.max(1, totalB);
    thumb = last - first + 1 >= total ? null : { top: ((first - 1) / total) * 100, height: ((last - first + 1) / total) * 100 };
  }

  function scheduleRuler() {
    if (!rulerFrame) rulerFrame = requestAnimationFrame(updateRuler);
  }

  function rulerJump(e) {
    const view = modifiedView();
    if (!view) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const line = view.state.doc.line(overviewLine((e.clientY - rect.top) / Math.max(1, rect.height), view.state.doc.lines));
    view.dispatch({ effects: EditorView.scrollIntoView(line.from, { y: "center" }) });
  }

  function sideWrappers() {
    return merge ? [merge.a.dom.parentElement, merge.b.dom.parentElement] : null;
  }

  function applySplit() {
    const sides = sideWrappers();
    if (!sides || !bodyEl) {
      handleLeft = null;
      return;
    }
    const [a, b] = sides;
    a.style.flex = `${ratio} 1 0`;
    b.style.flex = `${1 - ratio} 1 0`;
    a.style.minWidth = b.style.minWidth = "0";
    handleLeft = a.getBoundingClientRect().right - bodyEl.getBoundingClientRect().left;
  }

  function startSplitDrag(e) {
    if (!merge) return;
    e.preventDefault();
    const handle = e.currentTarget;
    handle.setPointerCapture(e.pointerId);
    const move = (ev) => {
      const rect = host.getBoundingClientRect();
      ratio = splitRatio(ev.clientX - rect.left, rect.width);
      applySplit();
    };
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      scheduleRuler();
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  }

  function resetSplit() {
    ratio = 0.5;
    applySplit();
  }

  function destroyView() {
    merge?.destroy();
    single?.destroy();
    merge = single = null;
    marks = [];
    thumb = null;
    handleLeft = null;
  }

  async function build() {
    const { MergeView, unifiedMergeView, getChunks: chunksOf } = await import("@codemirror/merge");
    getChunks = chunksOf;
    if (!host) return;
    const scroll = modifiedView()?.scrollDOM.scrollTop ?? 0;
    destroyView();
    const collapse = { margin: 3, minSize: 6 };
    if (inline) {
      single = new EditorView({
        parent: host,
        state: EditorState.create({ doc: data.modified, extensions: [sideExtensions(false), unifiedMergeView({ original: data.original, mergeControls: false, collapseUnchanged: collapse, gutter: true })] }),
      });
    } else {
      merge = new MergeView({ parent: host, a: { doc: data.original, extensions: sideExtensions(false) }, b: { doc: data.modified, extensions: sideExtensions(false) }, collapseUnchanged: collapse, gutter: true });
    }
    requestAnimationFrame(() => { const v = modifiedView(); if (v) v.scrollDOM.scrollTop = scroll; scheduleRuler(); applySplit(); });
  }

  async function load(first = false) {
    try {
      let next;
      if (compare) {
        const disk = await invoke("file_read", { path, host: remoteHost }).catch(() => ({ text: "" }));
        const buffer = compareTexts.get(panelId);
        if (buffer == null) throw t("El texto a comparar ya no está disponible. Vuelve a usar «Comparar» desde el editor.");
        next = { original: disk.text, modified: buffer, hunks: [], binary: false };
      } else if (prNumber != null) {
        await ensurePrCommits(invoke, { root, number: prNumber, url: prUrl, baseOid: baseRef, headOid: headRef, host: remoteHost });
        next = await invoke("git_compare_diff", { root, base: baseRef, head: headRef, path, orig, threeDot: true, host: remoteHost });
      } else if (baseRef && headRef) {
        next = await invoke("git_compare_diff", { root, base: baseRef, head: headRef, path, orig, threeDot, host: remoteHost });
      } else if (commit) {
        next = await invoke("git_commit_diff", { root, commit, path, orig, host: remoteHost });
      } else {
        next = await invoke("git_diff", { root, path, orig, staged, host: remoteHost });
      }
      error = "";
      if (!first && data && next.original === data.original && next.modified === data.modified) {
        data = next;
        return;
      }
      data = next;
      current = Math.min(current, Math.max(0, next.hunks.length - 1));
      if (next.binary || (!compare && next.original === next.modified)) destroyView();
      else await build();
    } catch (e) {
      error = String(e?.message ?? e);
      destroyView();
    }
  }

  function goto(index) {
    const view = modifiedView();
    if (!view || !data?.hunks.length) return;
    current = (index + data.hunks.length) % data.hunks.length;
    const hunk = data.hunks[current];
    const line = view.state.doc.line(Math.min(view.state.doc.lines, Math.max(1, hunk.new_start)));
    view.dispatch({ selection: EditorSelection.single(line.from), effects: EditorView.scrollIntoView(line.from, { y: "center" }) });
  }

  async function hunkAction(action) {
    const hunk = data?.hunks[current];
    if (!hunk) return;
    const runIt = async () => {
      busy = true;
      try {
        await invoke("git_hunk", { root, path, hunk, action, host: remoteHost });
      } catch (e) {
        onNotice(String(e));
      } finally {
        busy = false;
        load();
      }
    };
    if (action !== "revert") return runIt();
    onConfirm({ message: t("¿Revertir el bloque {n} de «{name}»?", { n: current + 1, name }), detail: t("Se pierden esos cambios del archivo. Esta acción no se puede deshacer."), action: t("Revertir bloque"), run: runIt });
  }

  async function fileAction(action) {
    busy = true;
    try {
      await invoke("git_files", { root, paths: [path], action, host: remoteHost });
    } catch (e) {
      onNotice(String(e));
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    void refresh;
    untrack(() => { if (data && !readonly) load(); });
  });

  $effect(() => {
    void themeRequest;
    untrack(() => { if (data && !data.binary) build(); });
  });

  onMount(async () => {
    loadIcons().then(() => (iconSrc = iconUrl(name)));
    language = (await languageFor(path).catch(() => null))?.support ?? null;
    resizeObserver = new ResizeObserver(() => applySplit());
    if (host) resizeObserver.observe(host);
    await load(true);
  });

  onDestroy(() => {
    cancelAnimationFrame(rulerFrame);
    resizeObserver?.disconnect();
    destroyView();
  });
</script>

<div class="diff">
  <header>
    {#if iconSrc}<img src={iconSrc} alt="" width="16" height="16" />{/if}
    <span class="title" title={path}>{name}</span>
    <span class="kind">{kindLabel}</span>
    <span class="spacer"></span>
    {#if data?.hunks.length}
      <span class="nav">
        <button title={t("Bloque anterior")} onclick={() => goto(current - 1)}><Icon name="up" size={14} /></button>
        <span>{current + 1}/{data.hunks.length}</span>
        <button title={t("Bloque siguiente")} onclick={() => goto(current + 1)}><Icon name="down" size={14} /></button>
      </span>
      {#if !readonly}
        {#if staged}
          <button disabled={busy} onclick={() => hunkAction("unstage")}>{t("Unstage bloque")}</button>
        {:else}
          <button disabled={busy} onclick={() => hunkAction("stage")}>{t("Stage bloque")}</button>
          <button class="danger" disabled={busy} onclick={() => hunkAction("revert")}>{t("Revertir bloque")}</button>
        {/if}
      {/if}
    {/if}
    {#if !readonly}
      {#if staged}
        <button disabled={busy} onclick={() => fileAction("unstage")}>{t("Unstage archivo")}</button>
      {:else}
        <button disabled={busy} onclick={() => fileAction("stage")}>{t("Stage archivo")}</button>
      {/if}
    {/if}
    <button title={inline ? t("Lado a lado") : t("En línea")} onclick={() => { onInline(!inline); }}><Icon name={inline ? "split" : "lines"} size={14} /></button>
    <button title={t("Abrir archivo")} onclick={() => onOpenFile(compare ? path : `${root}/${path}`)}><Icon name="external" size={14} /></button>
    {#if controls}{@render controls()}{/if}
  </header>
  {#if error}
    <p class="message">{error}</p>
  {:else if data?.binary}
    <p class="message">{t("Archivo binario: no se puede mostrar el diff.")}</p>
  {:else if data && !data.hunks.length && !compare && !commit && data.original === data.modified}
    <p class="message">{readonly ? t("Sin cambios en este archivo.") : staged ? t("Sin cambios en stage.") : t("Sin cambios sin stage.")}</p>
  {/if}
  <div class="body" bind:this={bodyEl}>
    <div class="host" bind:this={host} onscrollcapture={scheduleRuler}></div>
    {#if handleLeft != null}
      <div class="split-handle" style="left:{handleLeft}px" role="separator" aria-orientation="vertical" title={t("Arrastra para cambiar el ancho; doble clic para centrar")} onpointerdown={startSplitDrag} ondblclick={resetSplit}></div>
    {/if}
    {#if marks.length || thumb}
      <div class="ruler" class:inline={inline} role="presentation" title={t("Mapa de cambios")} onmousedown={rulerJump}>
        {#if thumb}<div class="thumb" style="top:{thumb.top}%;height:{thumb.height}%"></div>{/if}
        {#each marks as m, i (i)}
          <div class="mark {m.lane}" style="top:{m.top}%;height:{m.height}%"></div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .diff { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); container: pane / inline-size; }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; min-height: 30px; padding: 2px 6px 2px 10px; border-bottom: 1px solid var(--line); font-size: 12px; flex-shrink: 0; white-space: nowrap; overflow: hidden; }
  .title { font-weight: 600; }
  .kind { color: var(--fg-muted); font-size: 11px; }
  .spacer { flex: 1; }
  .nav { display: flex; align-items: center; gap: 2px; color: var(--fg-muted); font-size: 11px; }
  button { display: inline-flex; align-items: center; background: none; border: 1px solid transparent; color: var(--fg-muted); cursor: pointer; border-radius: var(--radius-ctl); padding: 2px 6px; font: inherit; font-size: 11px; }
  button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  button.danger:hover:not(:disabled) { color: var(--danger); border-color: var(--danger); }
  .message { margin: 0; padding: 8px 12px; color: var(--fg-muted); }
  .body { position: relative; flex: 1; min-height: 0; display: flex; }
  .split-handle { position: absolute; top: 0; bottom: 0; width: 7px; margin-left: -4px; cursor: col-resize; z-index: 5; }
  .split-handle::after { content: ""; position: absolute; top: 0; bottom: 0; left: 3px; width: 1px; background: var(--line); transition: background var(--ease); }
  .split-handle:hover::after { left: 2px; width: 3px; background: var(--accent); }
  .host { flex: 1; min-width: 0; min-height: 0; overflow: auto; }
  .ruler { position: relative; width: 14px; flex-shrink: 0; border-left: 1px solid var(--line); background: var(--bg); cursor: pointer; }
  .thumb { position: absolute; left: 0; right: 0; background: var(--bg-hover); border-top: 1px solid var(--line-focus); border-bottom: 1px solid var(--line-focus); pointer-events: none; }
  .mark { position: absolute; width: 6px; min-height: 3px; pointer-events: none; }
  .mark.a { left: 1px; background: var(--git-deleted, #c74e39); }
  .mark.b { right: 1px; background: var(--git-added, #73c991); }
  .ruler.inline .mark.a { height: 3px !important; }
  .host :global(.cm-mergeView) { height: 100%; }
  .host :global(.cm-mergeViewEditors) { min-height: 100%; }
  .host > :global(.cm-editor) { height: 100%; }
</style>
