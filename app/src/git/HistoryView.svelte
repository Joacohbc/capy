<script>
  import { onDestroy, untrack } from "svelte";
  import Combo from "@/lib/Combo.svelte";
  import Icon from "@/lib/Icon.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { iconUrl } from "@/icons/icons.js";
  import { layoutGraph } from "@/git/graph.js";
  import { orderCompareCommits, refChips, relativeTime, splitPath } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";

  const ROW = 24;
  const LANE = 12;
  const MAX_COMMITS = 3000;
  const PAGE = 300;

  let { root, remoteHost = null, model, gitTick = 0, iconsReady = false, onOpenCommitFile, onCompareCommits = null, onNotice } = $props();

  let commits = $state.raw([]);
  let branches = $state([]);
  let files = $state.raw([]);
  let compareBase = $state(null);
  let loading = $state(false);
  let exhausted = $state(false);
  let host;
  let scrollTop = $state(0);
  let viewHeight = $state(400);
  let timer = null;
  let generation = 0;

  const refresh = $derived(gitTick);
  const graph = $derived(layoutGraph(commits));
  const rows = $derived.by(() => {
    const out = [];
    commits.forEach((commit, i) => {
      out.push({ kind: "commit", key: commit.hash, commit, graph: graph[i] });
      if (commit.hash === model.expanded) for (const f of files) out.push({ kind: "file", key: `${commit.hash}:${f.path}`, commit, file: f, graph: graph[i] });
    });
    return out;
  });
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW) - 10));
  const end = $derived(Math.min(rows.length, Math.ceil((scrollTop + viewHeight) / ROW) + 10));

  async function load(reset) {
    const gen = reset ? ++generation : generation;
    loading = true;
    try {
      const page = await invoke("git_log", { root, branch: model.branch, query: model.query, skip: reset ? 0 : commits.length, host: remoteHost });
      if (gen !== generation) return;
      commits = reset ? page : [...commits, ...page].slice(0, MAX_COMMITS);
      exhausted = page.length < PAGE || commits.length >= MAX_COMMITS;
    } catch (e) {
      onNotice(String(e));
    } finally {
      if (gen === generation) loading = false;
    }
  }

  async function toggle(commit) {
    if (model.expanded === commit.hash) {
      model.expanded = null;
      files = [];
      return;
    }
    model.expanded = commit.hash;
    files = await invoke("git_commit_files", { root, commit: commit.hash, host: remoteHost }).catch((e) => { onNotice(String(e)); return []; });
  }

  function onScroll() {
    scrollTop = host.scrollTop;
    if (!loading && !exhausted && host.scrollTop + host.clientHeight > host.scrollHeight - ROW * 20) load(false);
  }

  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(() => load(true), 300);
  }

  function loadBranches() {
    invoke("git_branches", { root, host: remoteHost }).then((b) => (branches = b)).catch(() => {});
  }

  function reload() {
    load(true);
    loadBranches();
  }

  function pickForCompare(commit, e) {
    e.stopPropagation();
    if (!onCompareCommits) return;
    if (!compareBase) {
      compareBase = commit;
      return;
    }
    if (compareBase.hash === commit.hash) {
      compareBase = null;
      return;
    }
    const [base, head] = orderCompareCommits(compareBase, commit);
    compareBase = null;
    onCompareCommits(base, head);
  }

  $effect(() => {
    void refresh;
    untrack(reload);
  });

  onDestroy(() => clearTimeout(timer));

  const x = (lane) => lane * LANE + LANE / 2;
</script>

{#snippet lanes(g, node)}
  <svg width={g.width * LANE} height={ROW} class="graph">
    {#if node}
      {#each g.top as [a, b]}<path d="M{x(a)} 0 C{x(a)} {ROW / 4} {x(b)} {ROW / 4} {x(b)} {ROW / 2}" stroke="var(--lane-{a % 6})" />{/each}
      {#each g.bottom as [a, b]}<path d="M{x(a)} {ROW / 2} C{x(a)} {ROW * 3 / 4} {x(b)} {ROW * 3 / 4} {x(b)} {ROW}" stroke="var(--lane-{b % 6})" />{/each}
      <circle cx={x(g.col)} cy={ROW / 2} r="3.5" fill="var(--lane-{g.col % 6})" />
    {:else}
      {#each g.bottom as [, b]}<path d="M{x(b)} 0 L{x(b)} {ROW}" stroke="var(--lane-{b % 6})" />{/each}
    {/if}
  </svg>
{/snippet}

<div class="history">
  <div class="filters">
    <div class="search-row">
      <input bind:value={model.query} oninput={schedule} placeholder={t("Buscar en mensajes")} spellcheck="false" />
      <button class="refresh" disabled={loading} title={t("Actualizar")} onclick={reload}><Icon name="refresh" size={14} /></button>
    </div>
    <Combo
      wide
      value={model.branch}
      options={[{ value: "", label: t("Todas las ramas") }, ...branches]}
      searchPlaceholder={t("Buscar rama…")}
      onChange={(b) => { model.branch = b; load(true); }}
    />
    {#if compareBase}
      <div class="compare-bar">
        <span class="compare-text">{t("Base: {short} — elige otro commit", { short: compareBase.short })}</span>
        <button type="button" class="cancel-cmp" onclick={() => (compareBase = null)}>{t("Cancelar")}</button>
      </div>
    {/if}
  </div>
  <div class="list" bind:this={host} bind:clientHeight={viewHeight} onscroll={onScroll}>
    <div class="spacer" style="height:{rows.length * ROW}px">
      {#each rows.slice(start, end) as row, i (row.key)}
        {@const top = (start + i) * ROW}
        {#if row.kind === "commit"}
          {@const c = row.commit}
          <div class="row" class:open={model.expanded === c.hash} class:base={compareBase?.hash === c.hash} style="top:{top}px" role="button" tabindex="-1" title="{c.short} · {c.author}\n{c.subject}" onclick={() => toggle(c)} onkeydown={() => {}}>
            {@render lanes(row.graph, true)}
            {#each refChips(c.refs) as chip}<span class="chip {chip.kind}">{chip.label}</span>{/each}
            <span class="subject">{c.subject}</span>
            <span class="meta">{c.author.split(" ")[0]} · {relativeTime(c.time)}</span>
            {#if onCompareCommits}
              <button
                type="button"
                class="cmp-btn"
                class:active={compareBase?.hash === c.hash}
                title={compareBase ? (compareBase.hash === c.hash ? t("Cancelar comparación") : t("Comparar {base} con {head}", { base: compareBase.short, head: c.short })) : t("Comparar desde este commit")}
                onclick={(e) => pickForCompare(c, e)}
              ><Icon name="compare" size={13} /></button>
            {/if}
          </div>
        {:else}
          {@const parts = splitPath(row.file.path)}
          <div class="row file" style="top:{top}px" role="button" tabindex="-1" title={row.file.path} onclick={() => onOpenCommitFile(row.commit, row.file)} onkeydown={() => {}}>
            {@render lanes(row.graph, false)}
            {#if iconsReady}<img src={iconUrl(parts.name)} alt="" width="14" height="14" />{/if}
            <span class="subject">{parts.name}</span>
            <span class="meta dir">{parts.dir}</span>
            <span class="status s{row.file.status}">{row.file.status}</span>
          </div>
        {/if}
      {/each}
    </div>
    {#if !commits.length && !loading}<p class="empty">{model.query ? t("Ningún commit coincide.") : t("Sin commits.")}</p>{/if}
  </div>
</div>

<style>
  .history { flex: 1; min-height: 0; display: flex; flex-direction: column; --lane-0: #4fc1ff; --lane-1: #c586c0; --lane-2: #73c991; --lane-3: #e2c08d; --lane-4: #f48771; --lane-5: #b5cea8; }
  .filters { display: flex; flex-direction: column; gap: 6px; padding: 0 10px 8px; }
  .search-row { display: flex; align-items: center; gap: 4px; }
  .search-row input { flex: 1; min-width: 0; }
  .refresh { width: 28px; height: 28px; display: grid; place-items: center; background: none; border: 0; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; flex-shrink: 0; padding: 0; }
  .refresh:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .refresh:disabled { opacity: 0.5; cursor: default; }
  input { height: 28px; background: var(--bg-raised); color: var(--fg); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 0 10px; font: inherit; outline: none; }
  input::placeholder { color: var(--fg-faint); }
  input:focus { border-color: var(--accent); }
  .list { position: relative; flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; }
  .spacer { position: relative; }
  .row { position: absolute; left: 0; right: 0; height: 24px; display: flex; align-items: center; gap: 5px; padding: 0 8px 0 4px; cursor: pointer; white-space: nowrap; overflow: hidden; }
  .row:hover, .row.open { background: var(--bg-hover); }
  .row.base { background: color-mix(in srgb, var(--accent) 18%, transparent); }
  .compare-bar { display: flex; align-items: center; gap: 6px; padding: 4px 8px; border-radius: var(--radius-ctl); background: color-mix(in srgb, var(--accent) 14%, var(--bg-raised)); border: 1px solid var(--accent); font-size: 11px; }
  .compare-text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--fg); }
  .cancel-cmp { background: none; border: 0; color: var(--fg-muted); cursor: pointer; font: inherit; font-size: 11px; padding: 0 4px; border-radius: var(--radius-chip); }
  .cancel-cmp:hover { background: var(--bg-hover); color: var(--fg); }
  .cmp-btn { display: none; place-items: center; width: 20px; height: 20px; padding: 0; background: none; border: 0; border-radius: var(--radius-chip); color: var(--fg-muted); cursor: pointer; flex-shrink: 0; }
  .row:hover .cmp-btn, .cmp-btn.active { display: grid; }
  .cmp-btn:hover, .cmp-btn.active { background: var(--bg-selected); color: var(--accent); }
  .graph { flex-shrink: 0; }
  .graph path { fill: none; stroke-width: 1.6; }
  .chip { font-size: 10px; padding: 0 5px; border-radius: var(--radius-ctl); border: 1px solid var(--border); color: var(--fg); flex-shrink: 0; max-width: 110px; overflow: hidden; text-overflow: ellipsis; }
  .chip.head { background: color-mix(in srgb, var(--accent) 30%, transparent); border-color: var(--accent); }
  .chip.remote { color: var(--fg-muted); }
  .chip.tag { border-color: var(--warning); color: var(--warning); }
  .subject { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .meta { color: var(--fg-muted); font-size: 10px; flex-shrink: 0; }
  .meta.dir { flex-shrink: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .file .subject { flex: 0 1 auto; }
  .status { font-size: 10px; font-weight: 600; width: 10px; color: var(--git-modified, #e2c08d); }
  .status.sA { color: var(--git-added, #73c991); }
  .status.sD { color: var(--git-deleted, #c74e39); }
  .status.sR { color: var(--git-added, #73c991); }
  .empty { color: var(--fg-muted); padding: 8px 12px; margin: 0; font-size: 12px; }
</style>
