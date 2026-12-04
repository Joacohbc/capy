<script>
  import { onDestroy, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import Icon from "@/lib/Icon.svelte";
  import { iconUrl } from "@/icons/icons.js";
  import { relativeTime, splitPath } from "@/git/model.js";
  import { t, tn } from "@/lib/i18n.js";

  const STATES = [["open", t("Abiertos")], ["merged", t("Mergeados")], ["closed", t("Cerrados")], ["all", t("Todos")]];

  let {
    root,
    remoteHost = null,
    model,
    iconsReady = false,
    onOpenPrFile = null,
    onOpenPrMultiDiff = null,
    onComparePr = null,
    onNotice,
    onChanged,
    onGh,
  } = $props();

  let prs = $state([]);
  let loading = $state(false);
  let error = $state("");
  let missing = $state(false);
  let expanded = $state(null);
  let prSummary = $state(null);
  let loadingPr = $state(false);
  let prError = $state("");
  let timer = null;
  let generation = 0;
  let prGeneration = 0;

  async function load() {
    const gen = ++generation;
    loading = true;
    try {
      const result = await invoke("gh_prs", { root, state: model.state, query: model.query, host: remoteHost });
      if (gen !== generation) return;
      missing = result === null;
      onGh(!missing);
      prs = result ?? [];
      error = "";
    } catch (e) {
      if (gen === generation) error = String(e);
    } finally {
      if (gen === generation) loading = false;
    }
  }

  async function togglePr(pr) {
    if (expanded === pr.number) {
      prGeneration++;
      expanded = null;
      prSummary = null;
      loadingPr = false;
      prError = "";
      return;
    }
    expanded = pr.number;
    prSummary = null;
    prError = "";
    const gen = ++prGeneration;
    loadingPr = true;
    try {
      const result = await invoke("gh_pr_files", {
        root,
        number: pr.number,
        baseOid: pr.baseRefOid || null,
        headOid: pr.headRefOid || null,
        host: remoteHost,
      });
      if (gen !== prGeneration) return;
      prSummary = result;
    } catch (e) {
      if (gen === prGeneration) prError = String(e);
    } finally {
      if (gen === prGeneration) loadingPr = false;
    }
  }

  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(load, 400);
  }

  async function checkout(pr) {
    try {
      await invoke("gh_pr_checkout", { root, number: pr.number, host: remoteHost });
      onNotice(t("Rama de #{n} activa: {branch}", { n: pr.number, branch: pr.headRefName }));
      onChanged();
    } catch (e) {
      onNotice(String(e));
    }
  }

  const open = (pr) => invoke("open_url", { url: pr.url }).catch((e) => onNotice(String(e)));

  $effect(() => {
    void root;
    prGeneration++;
    expanded = null;
    prSummary = null;
    loadingPr = false;
    prError = "";
    untrack(load);
  });

  onDestroy(() => clearTimeout(timer));
</script>

<div class="prs">
  {#if missing}
    <p class="empty"><span class="nogh">no gh</span> {t("Instala y autentica la CLI de GitHub ({cmd}) para ver los pull requests.", { cmd: "gh auth login" })}</p>
  {:else}
    <div class="filters">
      <div class="search-row">
        <input bind:value={model.query} oninput={schedule} placeholder={t("Buscar (sintaxis de GitHub)")} spellcheck="false" />
        <button class="refresh" disabled={loading} title={t("Actualizar")} onclick={load}><Icon name="refresh" size={14} /></button>
      </div>
      <div class="chips">
        {#each STATES as [value, label]}
          <button class:on={model.state === value} onclick={() => { model.state = value; load(); }}>{label}</button>
        {/each}
      </div>
    </div>
    <div class="list">
      {#if error}<p class="empty error">{error}</p>{/if}
      {#each prs as pr (pr.number)}
        {@const isOpen = expanded === pr.number}
        <div class="row" class:open={isOpen} role="button" tabindex="-1" title={pr.title} onclick={() => togglePr(pr)} onkeydown={() => {}}>
          <span class="state {pr.isDraft ? 'draft' : pr.state.toLowerCase()}">{pr.isDraft ? t("borrador") : { OPEN: t("abierto"), MERGED: t("mergeado"), CLOSED: t("cerrado") }[pr.state] ?? pr.state}</span>
          <div class="text">
            <span class="title">#{pr.number} {pr.title}</span>
            <span class="meta">
              {pr.author?.login ?? ""} · {pr.baseRefName ? `${pr.baseRefName} ← ` : ""}{pr.headRefName} · {relativeTime(Date.parse(pr.updatedAt) / 1000)}
              {#if pr.additions || pr.deletions}
                · <span class="adds">+{pr.additions}</span> <span class="dels">-{pr.deletions}</span>
              {/if}
            </span>
          </div>
          {#if onOpenPrMultiDiff}
            <button class="tool icon-tool" title={t("Ver todos los cambios")} onclick={(e) => { e.stopPropagation(); onOpenPrMultiDiff(pr); }}><Icon name="split" size={13} /></button>
          {/if}
          <button class="tool icon-tool" title={t("Abrir en navegador")} onclick={(e) => { e.stopPropagation(); open(pr); }}><Icon name="external" size={13} /></button>
          {#if pr.state === "OPEN"}<button class="tool" title="gh pr checkout" onclick={(e) => { e.stopPropagation(); checkout(pr); }}>Checkout</button>{/if}
        </div>
        {#if isOpen}
          <div class="pr-details">
            <div class="pr-bar">
              <span class="pr-info">
                {#if prSummary}
                  {tn("{n} archivo", "{n} archivos", prSummary.files.length)}
                  {#if prSummary.fromPatch}<span class="badge" title={t("Obtenido desde gh pr diff sin cambiar de rama")}>gh</span>{/if}
                {:else if loadingPr}
                  {t("Cargando cambios…")}
                {/if}
              </span>
              {#if onOpenPrMultiDiff}
                <button class="bar-btn" title={t("Ver todos los cambios")} onclick={() => onOpenPrMultiDiff(pr)}><Icon name="split" size={12} /> {t("Ver diff")}</button>
              {/if}
              {#if prSummary && !prSummary.fromPatch && onComparePr}
                <button class="bar-btn" title={t("Abrir en Comparar")} onclick={() => onComparePr(pr)}><Icon name="compare" size={12} /> {t("Comparar")}</button>
              {/if}
              <button class="bar-btn" title={pr.url} onclick={() => open(pr)}><Icon name="external" size={12} /> GitHub</button>
            </div>
            {#if prError}
              <p class="empty error">{prError}</p>
            {:else if prSummary}
              {#if prSummary.truncated}
                <p class="warn">{t("Se muestran los primeros {n} archivos.", { n: prSummary.files.length })}</p>
              {/if}
              {#each prSummary.files as file (`${pr.number}:${file.status}:${file.orig ?? ""}:${file.path}`)}
                {@const parts = splitPath(file.path)}
                <div
                  class="file-row"
                  role="button"
                  tabindex="-1"
                  title={file.orig ? `${file.orig} → ${file.path}` : file.path}
                  onclick={() => onOpenPrFile?.(pr, file)}
                  onkeydown={() => {}}
                >
                  {#if iconsReady}<img src={iconUrl(parts.name)} alt="" width="14" height="14" />{/if}
                  <span class="fname">{parts.name}</span>
                  {#if parts.dir}<span class="fdir">{parts.dir}</span>{/if}
                  <span class="spacer"></span>
                  {#if file.additions != null || file.deletions != null}
                    <span class="stat">
                      {#if file.additions}<span class="adds">+{file.additions}</span>{/if}
                      {#if file.deletions}<span class="dels">-{file.deletions}</span>{/if}
                    </span>
                  {/if}
                  <span class="status s{file.status}">{file.status}</span>
                </div>
              {:else}
                <p class="empty">{t("Sin archivos cambiados.")}</p>
              {/each}
            {/if}
          </div>
        {/if}
      {:else}
        {#if !loading && !error}<p class="empty">{t("No hay pull requests.")}</p>{/if}
      {/each}
      {#if loading}<p class="empty">{t("Cargando…")}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .prs { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .filters { display: flex; flex-direction: column; gap: 4px; padding: 0 8px 6px; }
  .search-row { display: flex; align-items: center; gap: 4px; }
  .search-row input { flex: 1; min-width: 0; }
  .refresh { display: grid; place-items: center; width: 26px; height: 26px; padding: 0; flex-shrink: 0; }
  input { background: var(--bg-input, var(--bg)); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius-ctl); padding: 3px 6px; font: inherit; outline: none; }
  input:focus { border-color: var(--accent); }
  .chips { display: flex; gap: 2px; }
  button { background: none; border: 1px solid transparent; color: var(--fg-muted); cursor: pointer; border-radius: var(--radius-ctl); font: inherit; font-size: 11px; padding: 1px 6px; }
  button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  button:disabled { opacity: 0.5; cursor: default; }
  .chips button.on { border-color: var(--accent); color: var(--fg); }
  .list { flex: 1; min-height: 0; overflow-y: auto; }
  .row { display: flex; align-items: center; gap: 6px; padding: 4px 8px; cursor: pointer; }
  .row:hover, .row.open { background: var(--bg-hover); }
  .text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .title, .meta { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font-size: 10px; color: var(--fg-muted); }
  .state { font-size: 9px; text-transform: uppercase; padding: 1px 5px; border-radius: 8px; flex-shrink: 0; color: var(--accent-fg); background: var(--fg-muted); }
  .state.open { background: var(--git-added, #73c991); color: #000; }
  .state.merged { background: #a371f7; }
  .state.closed { background: var(--git-deleted, #c74e39); }
  .tool { visibility: hidden; flex-shrink: 0; }
  .icon-tool { display: grid; place-items: center; width: 22px; height: 22px; padding: 0; }
  .row:hover .tool, .row.open .tool { visibility: visible; }
  .pr-details { border-left: 2px solid var(--line); margin: 0 0 4px 12px; padding-left: 4px; }
  .pr-bar { display: flex; align-items: center; gap: 4px; padding: 3px 6px; font-size: 11px; color: var(--fg-muted); }
  .pr-info { flex: 1; min-width: 0; display: inline-flex; align-items: center; gap: 4px; }
  .badge { font-size: 9px; padding: 0 4px; border-radius: var(--radius-chip); border: 1px solid var(--line-focus); color: var(--fg-muted); }
  .bar-btn { display: inline-flex; align-items: center; gap: 3px; font-size: 10px; padding: 1px 5px; }
  .file-row { display: flex; align-items: center; gap: 5px; height: 24px; padding: 0 6px; cursor: pointer; white-space: nowrap; overflow: hidden; border-radius: var(--radius-chip); }
  .file-row:hover { background: var(--bg-hover); }
  .fname { flex: 0 1 auto; overflow: hidden; text-overflow: ellipsis; font-size: 12px; }
  .fdir { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--fg-muted); font-size: 10px; }
  .spacer { flex: 1; min-width: 0; }
  .stat { display: inline-flex; gap: 3px; font-size: 10px; font-family: var(--font-mono); font-variant-numeric: tabular-nums; flex-shrink: 0; }
  .adds { color: var(--git-added, #73c991); }
  .dels { color: var(--git-deleted, #c74e39); }
  .status { font-size: 10px; font-weight: 600; width: 10px; text-align: center; flex-shrink: 0; color: var(--git-modified, #e2c08d); }
  .status.sA, .status.sR, .status.sC { color: var(--git-added, #73c991); }
  .status.sD { color: var(--git-deleted, #c74e39); }
  .warn { margin: 0; padding: 3px 6px; font-size: 10px; color: var(--warning); }
  .empty { color: var(--fg-muted); padding: 8px 12px; margin: 0; font-size: 12px; }
  .error { color: var(--danger); }
  .nogh { font-size: 10px; padding: 0 5px; border-radius: var(--radius-ctl); border: 1px solid var(--warning); color: var(--warning); margin-right: 4px; }
</style>
