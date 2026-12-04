<script>
  import { onDestroy, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import Icon from "@/lib/Icon.svelte";
  import { dateTimeAgo, ensurePrCommits } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";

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
  let opening = $state(null);
  let timer = null;
  let generation = 0;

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

  /** Makes the PR's commits local, then shows it in the Compare tab with its summary. */
  async function openPr(pr) {
    if (opening != null) return;
    opening = pr.number;
    try {
      await ensurePrCommits(invoke, { root, number: pr.number, url: pr.url, baseOid: pr.baseRefOid, headOid: pr.headRefOid, host: remoteHost });
      onComparePr?.(pr);
    } catch (e) {
      onNotice(String(e));
    } finally {
      opening = null;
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
        <div class="row" class:busy={opening === pr.number} role="button" tabindex="-1" title={t("Abrir en Comparar")} onclick={() => openPr(pr)} onkeydown={() => {}}>
          <span class="state {pr.isDraft ? 'draft' : pr.state.toLowerCase()}">{pr.isDraft ? t("borrador") : { OPEN: t("abierto"), MERGED: t("mergeado"), CLOSED: t("cerrado") }[pr.state] ?? pr.state}</span>
          <div class="text">
            <span class="title" title={`#${pr.number} ${pr.title}`}>#{pr.number} {pr.title}</span>
            <span class="meta">
              {pr.author?.login ?? ""} · {pr.baseRefName ? `${pr.baseRefName} ← ` : ""}{pr.headRefName} · {dateTimeAgo(Date.parse(pr.updatedAt) / 1000)}
              {#if pr.additions || pr.deletions}
                · <span class="adds">+{pr.additions}</span> <span class="dels">-{pr.deletions}</span>
              {/if}
            </span>
          </div>
          <span class="actions">
          {#if onOpenPrMultiDiff}
            <button class="tool icon-tool" title={t("Ver todos los cambios")} onclick={(e) => { e.stopPropagation(); onOpenPrMultiDiff(pr); }}><Icon name="split" size={13} /></button>
          {/if}
          <button class="tool icon-tool" title={t("Abrir en navegador")} onclick={(e) => { e.stopPropagation(); open(pr); }}><Icon name="external" size={13} /></button>
          {#if pr.state === "OPEN"}<button class="tool" title="gh pr checkout" onclick={(e) => { e.stopPropagation(); checkout(pr); }}>Checkout</button>{/if}
          </span>
        </div>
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
  .row { position: relative; display: flex; align-items: center; gap: 6px; padding: 4px 8px; cursor: pointer; }
  .row:hover, .row.busy { background: var(--bg-hover); }
  .text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .title, .meta { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font-size: 10px; color: var(--fg-muted); }
  .state { font-size: 9px; text-transform: uppercase; padding: 1px 5px; border-radius: 8px; flex-shrink: 0; color: var(--accent-fg); background: var(--fg-muted); }
  .state.open { background: var(--git-added, #73c991); color: #000; }
  .state.merged { background: #a371f7; }
  .state.closed { background: var(--git-deleted, #c74e39); }
  .tool { flex-shrink: 0; }
  /* Actions float over the end of the row on hover, so the title and meta use the full width otherwise. */
  .actions { position: absolute; top: 0; bottom: 0; right: 0; display: none; align-items: center; gap: 2px; padding: 0 8px 0 24px; background: linear-gradient(to right, transparent, var(--bg-hover) 20px); }
  .icon-tool { display: grid; place-items: center; width: 22px; height: 22px; padding: 0; }
  .row.busy { cursor: progress; opacity: 0.7; }
  .row:hover .actions, .row:focus-within .actions { display: inline-flex; }
  .spacer { flex: 1; min-width: 0; }
  .adds { color: var(--git-added, #73c991); }
  .dels { color: var(--git-deleted, #c74e39); }
  .empty { color: var(--fg-muted); padding: 8px 12px; margin: 0; font-size: 12px; }
  .error { color: var(--danger); }
  .nogh { font-size: 10px; padding: 0 5px; border-radius: var(--radius-ctl); border: 1px solid var(--warning); color: var(--warning); margin-right: 4px; }
</style>
