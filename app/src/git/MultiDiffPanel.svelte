<script>
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import Icon from "@/lib/Icon.svelte";
  import FileDiffBlock from "@/git/FileDiffBlock.svelte";
  import { iconUrl, loadIcons } from "@/icons/icons.js";
  import { buildCompareTree, compareFileKey, DIFF_BATCH_SIZE, flattenCompareTree, nextBatchRange } from "@/git/batch.js";
  import { compareLabel, compareTotals, splitPath } from "@/git/model.js";
  import { t, tn } from "@/lib/i18n.js";

  let {
    root = "",
    remoteHost = null,
    baseRef = null,
    headRef = null,
    threeDot = true,
    prNumber = null,
    prTitle = "",
    inline = false,
    themeTick = 0,
    tokenColors = [],
    onFocusRequest = () => {},
    onOpenFile = () => {},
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
  let filter = $state("");
  let collapsedDirs = $state(new Set());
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
  const tree = $derived(buildCompareTree(files, filter));
  const treeRows = $derived(flattenCompareTree(tree, collapsedDirs));
  const visibleFiles = $derived(files.slice(0, loadedCount));
  const remaining = $derived(Math.max(0, files.length - loadedCount));
  const allCollapsed = $derived(visibleFiles.length > 0 && visibleFiles.every((f) => collapsedFiles.has(compareFileKey(f))));

  const titleLabel = $derived(
    prNumber != null
      ? `PR #${prNumber}${prTitle ? ` · ${prTitle}` : ""}`
      : compareLabel(baseRef ?? "", headRef ?? "", threeDot),
  );

  async function fetchBatch(start, end, gen) {
    const slice = files.slice(start, end);
    if (!slice.length) return;
    const targets = slice.map((f) => ({ path: f.path, orig: f.orig ?? null }));
    const batch =
      prNumber != null
        ? await invoke("gh_pr_diff_batch", {
            root,
            number: prNumber,
            baseOid: baseRef || null,
            headOid: headRef || null,
            files: targets,
            host: remoteHost,
          })
        : await invoke("git_compare_diff_batch", {
            root,
            base: baseRef,
            head: headRef,
            files: targets,
            threeDot,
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
      const result =
        prNumber != null
          ? await invoke("gh_pr_files", {
              root,
              number: prNumber,
              baseOid: baseRef || null,
              headOid: headRef || null,
              host: remoteHost,
            })
          : await invoke("git_compare_files", {
              root,
              base: baseRef,
              head: headRef,
              threeDot,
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

  function toggleDir(dirKey) {
    const next = new Set(collapsedDirs);
    if (next.has(dirKey)) next.delete(dirKey);
    else next.add(dirKey);
    collapsedDirs = next;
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
    <span class="title" title={titleLabel}>{titleLabel}</span>
    {#if summary}
      <span class="meta">
        {tn("{n} archivo", "{n} archivos", files.length)}
        {#if totals.additions || totals.deletions}
          · <span class="adds">+{totals.additions}</span> <span class="dels">-{totals.deletions}</span>
        {/if}
        {#if files.length > 0 && loadedCount < files.length}
          · {loadedCount}/{files.length}
        {/if}
        {#if summary.fromPatch}<span class="badge" title={t("Reconstruido desde gh pr diff: solo se ven los bloques cambiados y los números de línea son relativos al extracto")}>patch</span>{/if}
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

  <div class="body">
    {#if showTree}
      <aside class="tree">
        <div class="tree-search">
          <Icon name="search" size={12} />
          <input bind:value={filter} placeholder={t("Filtrar archivos…")} spellcheck="false" />
        </div>
        <div class="tree-list">
          {#each treeRows as row (row.key)}
            {#if row.kind === "dir"}
              <div
                class="trow dir"
                style="padding-left:{6 + row.depth * 12}px"
                role="button"
                tabindex="-1"
                title={row.name}
                onclick={() => toggleDir(row.dirKey)}
                onkeydown={() => {}}
              >
                <Icon name={row.collapsed ? "chevronRight" : "chevronDown"} size={12} />
                <Icon name="folder" size={13} />
                <span class="tname">{row.name}</span>
                <span class="tcount">{row.count}</span>
              </div>
            {:else}
              {@const f = row.file}
              <div
                class="trow file"
                class:active={activeFileKey === row.fileKey}
                style="padding-left:{18 + row.depth * 12}px"
                role="button"
                tabindex="-1"
                title={f.orig ? `${f.orig} → ${f.path}` : f.path}
                onclick={() => jumpToFile(row)}
                onkeydown={() => {}}
              >
                {#if iconsReady}<img src={iconUrl(row.name)} alt="" width="14" height="14" />{/if}
                <span class="tname">{row.name}</span>
                <span class="status s{f.status}">{f.status}</span>
              </div>
            {/if}
          {:else}
            {#if !loadingList}<p class="empty">{t("Sin resultados")}</p>{/if}
          {/each}
        </div>
      </aside>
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
                  <FileDiffBlock path={file.path} {diff} {inline} {themeTick} {tokenColors} {onFocusRequest} />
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
  .tree { width: 230px; flex-shrink: 0; display: flex; flex-direction: column; border-right: 1px solid var(--line); background: var(--bg-card); min-height: 0; }
  .tree-search { display: flex; align-items: center; gap: 5px; padding: 5px 8px; border-bottom: 1px solid var(--line); color: var(--fg-faint); }
  .tree-search input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--fg); font: inherit; font-size: 11px; }
  .tree-search input::placeholder { color: var(--fg-faint); }
  .tree-list { flex: 1; min-height: 0; overflow: auto; padding: 4px 0; }
  .trow { display: flex; align-items: center; gap: 5px; height: 24px; min-width: 100%; width: max-content; padding-right: 10px; box-sizing: border-box; cursor: pointer; font-size: 12px; white-space: nowrap; color: var(--fg); }
  .trow:hover { background: var(--bg-hover); }
  .trow.dir { color: var(--fg-muted); }
  .trow.active { background: var(--bg-selected); }
  .tname { flex: 1; white-space: nowrap; }
  .tcount { font-size: 10px; color: var(--fg-faint); font-variant-numeric: tabular-nums; }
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
