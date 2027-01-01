<script>
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import PanelIcon from "@/layout/PanelIcon.svelte";
  import { panelIcon } from "@/layout/panelIcon.js";
  import FileDiffBlock from "@/git/FileDiffBlock.svelte";
  import ChangeTree from "@/git/ChangeTree.svelte";
  import { iconUrl, loadIcons } from "@/icons/icons.js";
  import { buildCompareTree, compareFileKey, DIFF_BATCH_SIZE, nextBatchRange } from "@/git/batch.js";
  import { compareLabel, compareTotals, ensurePrCommits, splitPath, treeWidth } from "@/git/model.js";
  import { t, tn } from "@/lib/i18n.js";

  let {
    root = "",
    remoteHost = null,
    baseRef = null,
    headRef = null,
    threeDot = true,
    prNumber = null,
    prTitle = "",
    prUrl = "",
    inline = false,
    themeTick = 0,
    tokenColors = [],
    onFocusRequest = () => {},
    onOpenFile = () => {},
    onOpenFileDiff = null,
    onInline = () => {},
    controls = null,
  } = $props();

  let summary = $state(null);
  let loadedCount = $state(0);
  let diffs = $state.raw({});
  let loadingList = $state(false);
  let loadingBatch = $state(false);
  let error = $state("");
  let iconsReady = $state(false);
  let showTree = $state(true);
  let treeW = $state(300);
  let bodyEl = $state(null);

  function startTreeDrag(e) {
    e.preventDefault();
    const handle = e.currentTarget;
    handle.setPointerCapture(e.pointerId);
    const move = (ev) => {
      const rect = bodyEl.getBoundingClientRect();
      treeW = treeWidth(ev.clientX - rect.left, rect.width);
    };
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  }
  let filter = $state("");
  let sideRatio = $state(0.5);
  let collapsedFiles = $state(new Set());
  let activeFileKey = $state(null);
  // Keys of cards near the viewport: only these keep a CodeMirror view mounted.
  let nearKeys = $state.raw(new Set());
  // Last measured body height of each card, so an unmounted card keeps its place in the scroll.
  let bodyHeights = $state.raw({});
  let cardObserver = null;

  let streamEl;
  let sentinelEl;
  let observer = null;
  let generation = 0;
  let inFlightBatch = null;
  let cardEls = new Map();

  const files = $derived(summary?.files ?? []);
  const totals = $derived(compareTotals(files));
  const filterMatches = $derived(buildCompareTree(files, filter).length > 0);
  const visibleFiles = $derived(files.slice(0, loadedCount));
  const remaining = $derived(Math.max(0, files.length - loadedCount));
  const allCollapsed = $derived(visibleFiles.length > 0 && visibleFiles.every((f) => collapsedFiles.has(compareFileKey(f))));

  const titleLabel = $derived(
    prNumber != null
      ? `PR #${prNumber}${prTitle ? ` · ${prTitle}` : ""}`
      : compareLabel(baseRef ?? "", headRef ?? "", threeDot),
  );
  const frameIcon = $derived(panelIcon({ type: "panel", id: "multi-diff", kind: "diff", state: { multi: true } }, { agent: null, iconsReady }));

  async function fetchBatch(start, end, gen) {
    const slice = files.slice(start, end);
    if (!slice.length) return;
    const targets = slice.map((f) => ({ path: f.path, orig: f.orig ?? null }));
    const batch = await invoke("git_compare_diff_batch", {
      root,
      base: baseRef,
      head: headRef,
      files: targets,
      threeDot: prNumber != null || threeDot,
      host: remoteHost,
    });
    if (gen !== generation) return;
    const next = { ...diffs };
    slice.forEach((f, i) => {
      if (batch[i]) next[compareFileKey(f)] = batch[i];
    });
    diffs = next;
    loadedCount = Math.max(loadedCount, end);
  }

  async function loadNextBatch() {
    if (loadingList) return;
    if (inFlightBatch) return inFlightBatch;
    const range = nextBatchRange(files.length, loadedCount, DIFF_BATCH_SIZE);
    if (!range) return;
    const gen = generation;
    loadingBatch = true;
    const job = fetchBatch(range.start, range.end, gen)
      .catch((e) => {
        if (gen === generation) error = String(e);
      })
      .finally(() => {
        if (inFlightBatch === job) inFlightBatch = null;
        if (gen === generation) loadingBatch = false;
      });
    inFlightBatch = job;
    return job;
  }

  async function loadAll() {
    const gen = ++generation;
    inFlightBatch = null;
    loadingList = true;
    loadingBatch = false;
    error = "";
    summary = null;
    diffs = {};
    loadedCount = 0;
    collapsedFiles = new Set();
    nearKeys = new Set();
    bodyHeights = {};
    try {
      if (prNumber != null) {
        await ensurePrCommits(invoke, { root, number: prNumber, url: prUrl, baseOid: baseRef, headOid: headRef, host: remoteHost });
      }
      const result = await invoke("git_compare_files", {
        root,
        base: baseRef,
        head: headRef,
        threeDot: prNumber != null || threeDot,
        host: remoteHost,
      });
      if (gen !== generation) return;
      summary = result;
      loadingList = false;
      await loadNextBatch();
    } catch (e) {
      if (gen === generation) error = String(e);
    } finally {
      if (gen === generation) {
        loadingList = false;
        loadingBatch = false;
      }
    }
  }

  async function jumpToFile(row) {
    const key = row.fileKey;
    activeFileKey = key;
    if (collapsedFiles.has(key)) {
      const next = new Set(collapsedFiles);
      next.delete(key);
      collapsedFiles = next;
    }
    const gen = generation;
    while (loadedCount <= row.index && gen === generation) {
      if (inFlightBatch) {
        await inFlightBatch;
        continue;
      }
      if (!nextBatchRange(files.length, loadedCount, DIFF_BATCH_SIZE)) break;
      await loadNextBatch();
      if (error) break;
    }
    if (gen !== generation) return;
    await tick();
    if (gen !== generation) return;
    const el = cardEls.get(key);
    el?.scrollIntoView({ behavior: "smooth", block: "start" });
  }


  function toggleFile(key) {
    const next = new Set(collapsedFiles);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    collapsedFiles = next;
  }

  function toggleAllFiles() {
    if (allCollapsed) {
      collapsedFiles = new Set();
    } else {
      collapsedFiles = new Set(files.map(compareFileKey));
    }
  }

  function onCardsIntersect(entries) {
    let near = null;
    let heights = null;
    for (const entry of entries) {
      const key = entry.target.dataset.key;
      if (entry.isIntersecting) {
        if (nearKeys.has(key)) continue;
        near ??= new Set(nearKeys);
        near.add(key);
      } else if (nearKeys.has(key)) {
        const body = entry.target.querySelector(".file-body");
        if (body?.offsetHeight) (heights ??= { ...bodyHeights })[key] = body.offsetHeight;
        near ??= new Set(nearKeys);
        near.delete(key);
      }
    }
    if (heights) bodyHeights = heights;
    if (near) nearKeys = near;
  }

  function registerCard(node, key) {
    node.dataset.key = key;
    cardEls.set(key, node);
    cardObserver?.observe(node);
    return {
      destroy() {
        cardObserver?.unobserve(node);
        if (cardEls.get(key) === node) cardEls.delete(key);
      },
    };
  }

  $effect(() => {
    if (!streamEl) return;
    cardObserver = new IntersectionObserver(onCardsIntersect, { root: streamEl, rootMargin: "800px 0px" });
    for (const node of cardEls.values()) cardObserver.observe(node);
    return () => {
      cardObserver?.disconnect();
      cardObserver = null;
    };
  });

  $effect(() => {
    void sentinelEl;
    void streamEl;
    void remaining;
    observer?.disconnect();
    observer = null;
    if (!sentinelEl || !streamEl || remaining <= 0) return;
    observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) loadNextBatch();
      },
      { root: streamEl, rootMargin: "400px" },
    );
    observer.observe(sentinelEl);
    return () => {
      observer?.disconnect();
      observer = null;
    };
  });

  $effect(() => {
    void root;
    void baseRef;
    void headRef;
    void threeDot;
    void prNumber;
    untrack(loadAll);
  });

  onMount(() => {
    loadIcons().then(() => (iconsReady = true));
  });

  onDestroy(() => {
    observer?.disconnect();
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="multi-diff" onmousedown={() => onFocusRequest()}>
  <header>
    <button
      type="button"
      class="icon-btn"
      class:on={showTree}
      title={showTree ? t("Ocultar árbol de archivos") : t("Mostrar árbol de archivos")}
      onclick={() => (showTree = !showTree)}
    ><Icon name="files" size={14} /></button>
    <PanelIcon icon={frameIcon} size={14} />
    <span class="title" title={titleLabel}>{titleLabel}</span>
    {#if summary}
      <span class="meta">
        {tn(files.length, "{n} archivo", "{n} archivos")}
        {#if totals.additions || totals.deletions}
          · <span class="adds">+{totals.additions}</span> <span class="dels">-{totals.deletions}</span>
        {/if}
        {#if files.length > 0 && loadedCount < files.length}
          · {loadedCount}/{files.length}
        {/if}
      </span>
    {/if}
    <span class="spacer"></span>
    {#if visibleFiles.length}
      <button type="button" title={allCollapsed ? t("Expandir todos") : t("Colapsar todos")} onclick={toggleAllFiles}>
        <Icon name="collapse" size={14} />
      </button>
    {/if}
    <button type="button" title={inline ? t("Lado a lado") : t("En línea")} onclick={() => onInline(!inline)}>
      <Icon name={inline ? "split" : "lines"} size={14} />
    </button>
    <button type="button" disabled={loadingList} title={t("Actualizar")} onclick={loadAll}>
      <Icon name="refresh" size={14} />
    </button>
    {#if controls}{@render controls()}{/if}
  </header>

  <div class="body" bind:this={bodyEl}>
    {#if showTree}
      <aside class="tree" style="width:{treeW}px">
        <div class="tree-search">
          <Icon name="search" size={12} />
          <input bind:value={filter} placeholder={t("Filtrar archivos…")} spellcheck="false" />
        </div>
        <div class="tree-list">
          <ChangeTree {files} {filter} {iconsReady} activeKey={activeFileKey} onOpen={(_, row) => jumpToFile(row)} />
          {#if !loadingList && files.length && !filterMatches}<p class="empty">{t("Sin resultados")}</p>{/if}
        </div>
      </aside>
      <div class="tree-handle" role="separator" aria-orientation="vertical" title={t("Arrastra para cambiar el ancho; doble clic para restablecerlo")} onpointerdown={startTreeDrag} ondblclick={() => (treeW = 300)}></div>
    {/if}

    <div class="stream" bind:this={streamEl}>
      {#if error}
        <p class="empty error">{error}</p>
      {:else if loadingList}
        <p class="empty">{t("Cargando cambios…")}</p>
      {:else if summary && !files.length}
        <p class="empty">{t("Sin archivos cambiados.")}</p>
      {:else}
        {#if summary?.truncated}
          <p class="warn">{t("Se muestran los primeros {n} archivos.", { n: files.length })}</p>
        {/if}
        {#each visibleFiles as file (compareFileKey(file))}
          {@const key = compareFileKey(file)}
          {@const parts = splitPath(file.path)}
          {@const isCollapsed = collapsedFiles.has(key)}
          {@const diff = diffs[key]}
          <section class="file-card" use:registerCard={key}>
            <div
              class="file-head"
              role="button"
              tabindex="-1"
              onclick={() => { activeFileKey = key; toggleFile(key); }}
              onkeydown={() => {}}
            >
              <Icon name={isCollapsed ? "chevronRight" : "chevronDown"} size={13} />
              {#if iconsReady}<img src={iconUrl(parts.name)} alt="" width="14" height="14" />{/if}
              <span class="fpath" title={file.orig ? `${file.orig} → ${file.path}` : file.path}>
                {#if file.orig}<span class="fdir">{file.orig} → </span>{/if}{#if parts.dir}<span class="fdir">{parts.dir}/</span>{/if}<span class="fname">{parts.name}</span>
              </span>
              <span class="spacer"></span>
              {#if file.additions != null || file.deletions != null}
                <span class="stat">
                  {#if file.additions}<span class="adds">+{file.additions}</span>{/if}
                  {#if file.deletions}<span class="dels">-{file.deletions}</span>{/if}
                </span>
              {/if}
              <span class="status s{file.status}">{file.status}</span>
              {#if onOpenFileDiff}
                <button
                  type="button"
                  class="open-btn"
                  title={t("Abrir el diff de este archivo en una pestaña nueva")}
                  onclick={(e) => { e.stopPropagation(); onOpenFileDiff(file); }}
                ><Icon name="compare" size={13} /></button>
              {/if}
              {#if file.status !== "D"}
                <button
                  type="button"
                  class="open-btn"
                  title={t("Abrir archivo")}
                  onclick={(e) => { e.stopPropagation(); onOpenFile(`${root}/${file.path}`); }}
                ><Icon name="external" size={13} /></button>
              {/if}
            </div>
            {#if !isCollapsed}
              <div class="file-body">
                {#if diff && nearKeys.has(key)}
                  <FileDiffBlock path={file.path} {diff} {inline} {themeTick} {tokenColors} {onFocusRequest} ratio={sideRatio} onRatio={(r) => (sideRatio = r)} />
                {:else if diff}
                  <div class="placeholder" style="height:{bodyHeights[key] ?? 120}px"></div>
                {:else}
                  <p class="empty">{t("Cargando…")}</p>
                {/if}
              </div>
            {/if}
          </section>
        {/each}
        {#if remaining > 0}
          <div class="more" bind:this={sentinelEl}>
            <button type="button" class="more-btn" disabled={loadingBatch} onclick={loadNextBatch}>
              {loadingBatch ? t("Cargando…") : t("Cargar más ({n} restantes)", { n: remaining })}
            </button>
          </div>
        {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .multi-diff { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg-card); }
  header { display: flex; align-items: center; gap: 6px; min-height: 30px; padding: 2px 6px 2px 8px; border-bottom: 1px solid var(--line); font-size: 12px; flex-shrink: 0; white-space: nowrap; overflow: hidden; }
  .title { font-weight: 600; overflow: hidden; text-overflow: ellipsis; max-width: 45%; }
  .meta { color: var(--fg-muted); font-size: 11px; display: inline-flex; align-items: center; gap: 4px; font-variant-numeric: tabular-nums; }
  .badge { font-size: 9px; padding: 0 4px; border-radius: var(--radius-chip); border: 1px solid var(--line-focus); color: var(--fg-muted); }
  .spacer { flex: 1; min-width: 0; }
  button { display: inline-flex; align-items: center; background: none; border: 1px solid transparent; color: var(--fg-muted); cursor: pointer; border-radius: var(--radius-ctl); padding: 2px 6px; font: inherit; font-size: 11px; }
  button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  button:disabled { opacity: 0.5; cursor: default; }
  .icon-btn.on { color: var(--fg); background: var(--bg-selected); }
  .body { flex: 1; min-height: 0; display: flex; }
  .tree-handle { width: 5px; margin-left: -3px; margin-right: -2px; flex-shrink: 0; cursor: col-resize; z-index: 2; position: relative; }
  .tree-handle:hover { background: var(--accent); }
  .tree { flex-shrink: 0; max-width: 60%; min-width: 140px; display: flex; flex-direction: column; border-right: 1px solid var(--line); background: var(--bg-card); min-height: 0; }
  .tree-search { display: flex; align-items: center; gap: 5px; padding: 5px 8px; border-bottom: 1px solid var(--line); color: var(--fg-faint); }
  .tree-search input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--fg); font: inherit; font-size: 11px; }
  .tree-search input::placeholder { color: var(--fg-faint); }
  .tree-list { flex: 1; min-height: 0; overflow: auto; padding: 4px 0; }
  .stream { flex: 1; min-width: 0; min-height: 0; overflow-y: auto; padding: 8px 10px; display: flex; flex-direction: column; gap: 10px; }
  .file-card { border: 1px solid var(--line); border-radius: var(--radius-ctl); overflow: hidden; background: var(--bg-card); flex-shrink: 0; }
  .file-head { position: sticky; top: 0; z-index: 2; display: flex; align-items: center; gap: 6px; height: 30px; padding: 0 8px; background: var(--bg-raised); border-bottom: 1px solid var(--line); cursor: pointer; font-size: 12px; white-space: nowrap; overflow: hidden; }
  .file-head:hover { background: var(--bg-hover); }
  .fpath { overflow: hidden; text-overflow: ellipsis; }
  .fdir { color: var(--fg-muted); }
  .fname { font-weight: 600; color: var(--fg); }
  .open-btn { padding: 2px 4px; }
  .file-body { min-height: 0; }
  .placeholder { background: var(--bg-card); }
  .stat { display: inline-flex; gap: 4px; font-size: 10px; font-family: var(--font-mono); font-variant-numeric: tabular-nums; flex-shrink: 0; }
  .adds { color: var(--git-added, #73c991); }
  .dels { color: var(--git-deleted, #c74e39); }
  .status { font-size: 10px; font-weight: 600; width: 12px; text-align: center; flex-shrink: 0; color: var(--git-modified, #e2c08d); }
  .status.sA, .status.sR, .status.sC { color: var(--git-added, #73c991); }
  .status.sD { color: var(--git-deleted, #c74e39); }
  .more { display: flex; justify-content: center; padding: 8px 0 16px; }
  .more-btn { border: 1px solid var(--line); padding: 4px 12px; color: var(--fg); background: var(--bg-raised); }
  .warn { margin: 0; padding: 6px 10px; font-size: 11px; color: var(--warning); background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); }
  .empty { margin: 0; padding: 10px 12px; color: var(--fg-muted); font-size: 12px; }
  .error { color: var(--danger); }
</style>
