<script>
  import { onDestroy, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import Combo from "@/lib/Combo.svelte";
  import Icon from "@/lib/Icon.svelte";
  import { iconUrl } from "@/icons/icons.js";
  import { compareTotals, defaultCompareBase, isPinnedCompare, shortRef, splitPath } from "@/git/model.js";
  import { t, tn } from "@/lib/i18n.js";

  let {
    root,
    remoteHost = null,
    currentBranch = null,
    model,
    gitTick = 0,
    iconsReady = false,
    onOpenCompareFile,
    onOpenCompareMultiDiff = null,
  } = $props();

  let refs = $state([]);
  let summary = $state(null);
  let loading = $state(false);
  let error = $state("");
  let generation = 0;
  let refsGen = 0;
  let tickTimer = null;
  let seenTick = null;

  const totals = $derived(compareTotals(summary?.files));
  const refOptions = $derived(refs.map((r) => ({ value: r, label: r })));

  async function loadRefs() {
    const gen = ++refsGen;
    try {
      const list = await invoke("git_refs", { root, host: remoteHost });
      if (gen !== refsGen) return;
      refs = Array.isArray(list) ? list : [];
      if (!model.head) model.head = currentBranch || "HEAD";
      if (!model.base) model.base = defaultCompareBase(refs, model.head);
    } catch {
      if (gen === refsGen) refs = [];
    }
  }

  async function loadCompare() {
    const base = model.base?.trim();
    const head = model.head?.trim();
    if (!base || !head) {
      summary = null;
      error = "";
      return;
    }
    const gen = ++generation;
    loading = true;
    try {
      const result = await invoke("git_compare_files", {
        root,
        base,
        head,
        threeDot: model.threeDot,
        host: remoteHost,
      });
      if (gen !== generation) return;
      summary = result;
      error = "";
    } catch (e) {
      if (gen !== generation) return;
      summary = null;
      error = String(e);
    } finally {
      if (gen === generation) loading = false;
    }
  }

  function swap() {
    const prev = model.base;
    model.base = model.head;
    model.head = prev;
  }

  function reload() {
    loadRefs().then(loadCompare);
  }

  $effect(() => {
    void root;
    untrack(loadRefs);
  });

  $effect(() => {
    void root;
    void model.base;
    void model.head;
    void model.threeDot;
    untrack(loadCompare);
  });

  // A repo change only matters while a side is a moving ref (branch, tag, HEAD~n); two commit
  // hashes never change. Debounced because a commit or checkout fires several ticks in a row.
  $effect(() => {
    const next = gitTick;
    untrack(() => {
      const first = seenTick === null;
      if (next === seenTick) return;
      seenTick = next;
      if (first) return;
      clearTimeout(tickTimer);
      tickTimer = setTimeout(() => {
        if (isPinnedCompare(model.base, model.head)) loadRefs();
        else reload();
      }, 400);
    });
  });

  onDestroy(() => clearTimeout(tickTimer));
</script>

<div class="compare">
  <div class="controls">
    <div class="ref-row">
      <span class="label">{t("Base")}</span>
      <Combo
        wide
        allowCustom
        value={model.base}
        options={refOptions}
        placeholder={t("Rama, tag o commit…")}
        searchPlaceholder={t("Buscar o escribir ref…")}
        onChange={(v) => (model.base = v)}
      />
    </div>
    <div class="ref-row">
      <span class="label">{t("Head")}</span>
      <Combo
        wide
        allowCustom
        value={model.head}
        options={refOptions}
        placeholder={t("Rama, tag o commit…")}
        searchPlaceholder={t("Buscar o escribir ref…")}
        onChange={(v) => (model.head = v)}
      />
    </div>
    <div class="toolbar">
      <button
        type="button"
        class="mode"
        class:on={model.threeDot}
        title={t("Cambios desde el ancestro común (como un PR)")}
        onclick={() => (model.threeDot = true)}
      >base…head</button>
      <button
        type="button"
        class="mode"
        class:on={!model.threeDot}
        title={t("Diferencia directa entre ambos árboles")}
        onclick={() => (model.threeDot = false)}
      >base..head</button>
      <span class="spacer"></span>
      <button type="button" class="icon-btn" title={t("Invertir referencias")} onclick={swap}><Icon name="swap" size={14} /></button>
      <button type="button" class="icon-btn" disabled={loading} title={t("Actualizar")} onclick={reload}><Icon name="refresh" size={14} /></button>
    </div>
  </div>

  {#if summary && !error}
    <div class="summary">
      <span>{tn("{n} archivo", "{n} archivos", summary.files.length)}</span>
      {#if totals.additions || totals.deletions}
        <span class="adds">+{totals.additions}</span>
        <span class="dels">-{totals.deletions}</span>
      {/if}
      {#if summary.commits > 0}
        <span class="commits">· {tn("{n} commit", "{n} commits", summary.commits)}</span>
      {/if}
      <span class="spacer"></span>
      {#if summary.files.length > 0 && onOpenCompareMultiDiff}
        <button
          type="button"
          class="view-all"
          title={t("Ver todos los cambios")}
          onclick={() => onOpenCompareMultiDiff({ base: model.base, head: model.head, threeDot: model.threeDot })}
        ><Icon name="split" size={12} /> {t("Ver diff")}</button>
      {/if}
    </div>
    {#if summary.truncated}
      <p class="warn">{t("Se muestran los primeros {n} archivos.", { n: summary.files.length })}</p>
    {/if}
  {/if}

  <div class="list">
    {#if error}
      <p class="empty error">{error}</p>
    {:else if loading && !summary}
      <p class="empty">{t("Cargando…")}</p>
    {:else if summary && !summary.files.length}
      <p class="empty">{t("Sin diferencias entre {base} y {head}.", { base: shortRef(model.base), head: shortRef(model.head) })}</p>
    {:else if summary}
      {#each summary.files as file (`${file.status}:${file.orig ?? ""}:${file.path}`)}
        {@const parts = splitPath(file.path)}
        <div
          class="row"
          role="button"
          tabindex="-1"
          title={file.orig ? `${file.orig} → ${file.path}` : file.path}
          onclick={() => onOpenCompareFile({ base: model.base, head: model.head, threeDot: model.threeDot, file })}
          onkeydown={() => {}}
        >
          {#if iconsReady}<img src={iconUrl(parts.name)} alt="" width="14" height="14" />{/if}
          <span class="name">{parts.name}</span>
          {#if parts.dir}<span class="dir">{parts.dir}</span>{/if}
          <span class="spacer"></span>
          {#if file.additions != null || file.deletions != null}
            <span class="stat">
              {#if file.additions}<span class="adds">+{file.additions}</span>{/if}
              {#if file.deletions}<span class="dels">-{file.deletions}</span>{/if}
            </span>
          {/if}
          <span class="status s{file.status}">{file.status}</span>
        </div>
      {/each}
    {/if}
  </div>
</div>

<style>
  .compare { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .controls { display: flex; flex-direction: column; gap: 6px; padding: 0 10px 8px; }
  .ref-row { display: grid; grid-template-columns: 38px 1fr; align-items: center; gap: 6px; }
  .label { font-size: 11px; color: var(--fg-muted); }
  .toolbar { display: flex; align-items: center; gap: 4px; }
  .mode { height: 24px; padding: 0 7px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg-muted); font: inherit; font-size: 11px; font-family: var(--font-mono); cursor: pointer; }
  .mode:hover { color: var(--fg); border-color: var(--line-focus); }
  .mode.on { color: var(--fg); border-color: var(--accent); background: color-mix(in srgb, var(--accent) 18%, var(--bg-raised)); }
  .icon-btn { width: 26px; height: 26px; display: grid; place-items: center; background: none; border: 0; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; padding: 0; }
  .icon-btn:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .icon-btn:disabled { opacity: 0.5; cursor: default; }
  .spacer { flex: 1; min-width: 0; }
  .summary { display: flex; align-items: center; gap: 6px; padding: 4px 10px 6px; font-size: 11px; color: var(--fg-muted); border-bottom: 1px solid var(--line); font-variant-numeric: tabular-nums; }
  .view-all { display: inline-flex; align-items: center; gap: 3px; height: 20px; padding: 0 6px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-chip); color: var(--fg); font: inherit; font-size: 10px; cursor: pointer; flex-shrink: 0; }
  .view-all:hover { background: var(--bg-hover); border-color: var(--line-focus); }
  .warn { margin: 0; padding: 4px 10px; font-size: 11px; color: var(--warning); border-bottom: 1px solid var(--line); }
  .list { flex: 1; min-height: 0; overflow-y: auto; }
  .row { display: flex; align-items: center; gap: 5px; height: 24px; padding: 0 10px; cursor: pointer; white-space: nowrap; overflow: hidden; }
  .row:hover { background: var(--bg-hover); }
  .name { flex: 0 1 auto; overflow: hidden; text-overflow: ellipsis; }
  .dir { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--fg-muted); font-size: 10px; }
  .stat { display: inline-flex; gap: 3px; font-size: 10px; font-family: var(--font-mono); font-variant-numeric: tabular-nums; flex-shrink: 0; }
  .adds { color: var(--git-added, #73c991); }
  .dels { color: var(--git-deleted, #c74e39); }
  .status { font-size: 10px; font-weight: 600; width: 10px; text-align: center; flex-shrink: 0; color: var(--git-modified, #e2c08d); }
  .status.sA, .status.sR, .status.sC { color: var(--git-added, #73c991); }
  .status.sD { color: var(--git-deleted, #c74e39); }
  .empty { color: var(--fg-muted); padding: 8px 12px; margin: 0; font-size: 12px; }
  .error { color: var(--danger); }
</style>
