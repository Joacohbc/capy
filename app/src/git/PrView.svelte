<script>
  import { onDestroy, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import Icon from "@/lib/Icon.svelte";
  import { relativeTime } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";

  const STATES = [["open", t("Abiertos")], ["merged", t("Mergeados")], ["closed", t("Cerrados")], ["all", t("Todos")]];

  let { root, remoteHost = null, model, onNotice, onChanged, onGh } = $props();

  let prs = $state([]);
  let loading = $state(false);
  let error = $state("");
  let missing = $state(false);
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
        <div class="row" role="button" tabindex="-1" title={pr.url} onclick={() => open(pr)} onkeydown={() => {}}>
          <span class="state {pr.isDraft ? 'draft' : pr.state.toLowerCase()}">{pr.isDraft ? t("borrador") : { OPEN: t("abierto"), MERGED: t("mergeado"), CLOSED: t("cerrado") }[pr.state] ?? pr.state}</span>
          <div class="text">
            <span class="title">#{pr.number} {pr.title}</span>
            <span class="meta">{pr.author?.login ?? ""} · {pr.headRefName} · {relativeTime(Date.parse(pr.updatedAt) / 1000)}</span>
          </div>
          {#if pr.state === "OPEN"}<button class="tool" title="gh pr checkout" onclick={(e) => { e.stopPropagation(); checkout(pr); }}>Checkout</button>{/if}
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
  .row { display: flex; align-items: center; gap: 6px; padding: 4px 8px; cursor: pointer; }
  .row:hover { background: var(--bg-hover); }
  .text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .title, .meta { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font-size: 10px; color: var(--fg-muted); }
  .state { font-size: 9px; text-transform: uppercase; padding: 1px 5px; border-radius: 8px; flex-shrink: 0; color: var(--accent-fg); background: var(--fg-muted); }
  .state.open { background: var(--git-added, #73c991); color: #000; }
  .state.merged { background: #a371f7; }
  .state.closed { background: var(--git-deleted, #c74e39); }
  .tool { visibility: hidden; }
  .row:hover .tool { visibility: visible; }
  .empty { color: var(--fg-muted); padding: 8px 12px; margin: 0; font-size: 12px; }
  .error { color: var(--danger); }
  .nogh { font-size: 10px; padding: 0 5px; border-radius: var(--radius-ctl); border: 1px solid var(--warning); color: var(--warning); margin-right: 4px; }
  code { font-family: var(--font-mono); }
</style>
