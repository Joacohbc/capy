<script>
  import { listRowHeight } from "@/lib/viewport.js";
  import { onDestroy, onMount } from "svelte";
  import { invoke, Channel } from "@/lib/ipc.js";
  import { iconUrl } from "@/icons/icons.js";
  import Icon from "@/lib/Icon.svelte";
  import { flattenResults, segments } from "@/search/results.js";
  import { t } from "@/lib/i18n.js";

  const ROW_HEIGHT = listRowHeight(26);
  const DEBOUNCE_MS = 250;

  let { root, remoteHost = null, model, iconsReady = false, onOpen } = $props();

  let input;
  let host;
  let scrollTop = $state(0);
  let viewHeight = $state(400);
  let timer = null;
  let searchId = 0;

  const rows = $derived(flattenResults(model.files, model.collapsed));
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - 10));
  const end = $derived(Math.min(rows.length, Math.ceil((scrollTop + viewHeight) / ROW_HEIGHT) + 10));

  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(run, DEBOUNCE_MS);
  }

  function run() {
    const id = ++searchId;
    model.files = [];
    model.summary = null;
    model.error = "";
    model.collapsed = new Set();
    if (!model.query) {
      invoke("search_cancel", { host: remoteHost });
      model.running = false;
      return;
    }
    model.running = true;
    const events = new Channel();
    let pending = [];
    let flushQueued = false;
    const flush = () => {
      flushQueued = false;
      if (id !== searchId || !pending.length) return;
      model.files = [...model.files, ...pending];
      pending = [];
    };
    events.onmessage = (event) => {
      if (event.id !== id) return;
      if (event.kind === "file") {
        pending.push(event.file);
        if (!flushQueued) { flushQueued = true; requestAnimationFrame(flush); }
      } else {
        flush();
        model.running = false;
        if (event.kind === "done") model.summary = event.summary;
        else model.error = event.message;
      }
    };
    const options = { case_sensitive: model.caseSensitive, whole_word: model.wholeWord, regex: model.regex, include: model.include, exclude: model.exclude };
    invoke("search_start", { id, root, query: model.query, options, host: remoteHost, events });
  }

  function toggle(key) {
    model[key] = !model[key];
    run();
  }

  function toggleFile(path) {
    const next = new Set(model.collapsed);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    model.collapsed = next;
  }

  function onKeyDown(e) {
    if (e.key === "Enter") { e.preventDefault(); clearTimeout(timer); run(); }
    if (e.key === "Escape" && model.running) { e.preventDefault(); invoke("search_cancel", { host: remoteHost }); model.running = false; }
  }

  export function focus() {
    input?.focus();
    input?.select();
  }

  onMount(focus);
  onDestroy(() => clearTimeout(timer));

  const totalMatches = $derived(model.files.reduce((n, f) => n + f.matches.length, 0));
</script>

<div class="search">
  <div class="form">
    <div class="field">
      <span class="lead"><Icon name="search" size={13} /></span>
      <input bind:this={input} bind:value={model.query} oninput={schedule} onkeydown={onKeyDown} placeholder={t("Buscar")} spellcheck="false" />
      <button class:on={model.caseSensitive} title={t("Distinguir mayúsculas")} onclick={() => toggle("caseSensitive")}>Aa</button>
      <button class:on={model.wholeWord} title={t("Palabra completa")} onclick={() => toggle("wholeWord")}><u>ab</u></button>
      <button class:on={model.regex} title={t("Expresión regular")} onclick={() => toggle("regex")}>.*</button>
    </div>
    <input class="glob" bind:value={model.include} oninput={schedule} onkeydown={onKeyDown} placeholder={t("Incluir (p. ej. src/**, *.rs)")} spellcheck="false" />
    <input class="glob" bind:value={model.exclude} oninput={schedule} onkeydown={onKeyDown} placeholder={t("Excluir (p. ej. **/*.test.js)")} spellcheck="false" />
    <div class="summary">
      {#if model.error}
        <span class="error">{model.error}</span>
      {:else if model.running}
        {t("Buscando… {n} resultados", { n: totalMatches })} <button class="link" onclick={() => { invoke("search_cancel", { host: remoteHost }); model.running = false; }}>{t("Detener")}</button>
      {:else if model.summary}
        {t("{n} resultados en {files} archivos", { n: model.summary.matches, files: model.summary.files })}{model.summary.truncated ? " " + t("(tope alcanzado: afina la búsqueda)") : ""}{model.summary.cancelled ? " " + t("(detenida)") : ""}
      {/if}
    </div>
  </div>
  <div class="results" bind:this={host} bind:clientHeight={viewHeight} onscroll={() => (scrollTop = host.scrollTop)}>
    <div class="spacer" style="height:{rows.length * ROW_HEIGHT}px">
      {#each rows.slice(start, end) as row, i (row.key)}
        {@const top = (start + i) * ROW_HEIGHT}
        {#if row.kind === "file"}
          <button class="row file" style="top:{top}px" onclick={() => toggleFile(row.file.path)} title={row.file.path}>
            <span class="chevron"><Icon name={row.open ? "chevronDown" : "chevronRight"} size={12} /></span>
            {#if iconsReady}<img src={iconUrl(row.file.relative.split("/").pop())} alt="" width="16" height="16" />{/if}
            <span class="name">{row.file.relative.split("/").pop()}</span>
            <span class="dir">{row.file.relative.split("/").slice(0, -1).join("/")}</span>
            <span class="count">{row.file.matches.length}{row.file.truncated ? "+" : ""}</span>
          </button>
        {:else}
          <button class="row match" style="top:{top}px" onclick={() => onOpen(row.file.path, { line: row.match.line, col: (row.match.ranges[0]?.[0] ?? 0) + 1 })}>
            <span class="text">{#each segments(row.match.text, row.match.ranges) as seg}<span class:hit={seg.hit}>{seg.text}</span>{/each}</span>
            <span class="ln">{row.match.line}</span>
          </button>
        {/if}
      {/each}
    </div>
  </div>
</div>

<style>
  .search { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .form { display: flex; flex-direction: column; gap: 6px; padding: 0 10px 8px; }
  .field { display: flex; align-items: center; height: 30px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); transition: border-color var(--ease); }
  .lead { display: grid; place-items: center; padding: 0 2px 0 8px; color: var(--fg-faint); }
  .field:focus-within { border-color: var(--accent); }
  .field input { flex: 1; min-width: 0; border: 0; background: none; }
  input { height: 28px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg); font: inherit; padding: 0 8px; outline: none; }
  input::placeholder { color: var(--fg-faint); }
  input.glob:focus { border-color: var(--accent); }
  .field button { background: none; border: 1px solid transparent; border-radius: var(--radius-chip); width: 24px; height: 22px; margin-right: 3px; font-family: var(--font-mono); padding: 0; font-size: 11px; color: var(--fg-muted); cursor: pointer; }
  .field button.on { background: color-mix(in srgb, var(--accent) 22%, transparent); color: var(--fg); }
  .summary { font-size: 11px; color: var(--fg-muted); min-height: 16px; }
  .error { color: var(--danger); }
  .link { background: none; border: 0; color: var(--accent-text, var(--accent)); cursor: pointer; padding: 0; font-size: 11px; }
  .results { position: relative; flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; }
  .spacer { position: relative; }
  .row { position: absolute; left: 6px; right: 6px; height: var(--list-row, 26px); border-radius: var(--radius-ctl); color: inherit; font: inherit; display: flex; align-items: center; gap: 6px; padding: 0 8px; background: none; border: 0; text-align: left; cursor: pointer; white-space: nowrap; overflow: hidden; }
  .row:hover { background: var(--bg-hover); }
  .chevron { width: 12px; flex: none; display: grid; place-items: center; color: var(--fg-muted); }
  .name { flex-shrink: 0; }
  .dir { color: var(--fg-faint); font-size: 11px; overflow: hidden; text-overflow: ellipsis; flex: 1; min-width: 0; }
  .count { font-size: 10px; padding: 0 6px; border-radius: 8px; background: var(--bg-selected); font-variant-numeric: tabular-nums; }
  .match { padding-left: 32px; }
  .text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; font-family: var(--font-mono); font-size: 12px; }
  .hit { background: color-mix(in srgb, var(--warning) 35%, transparent); border-radius: 2px; color: var(--fg); }
  .ln { font-size: 10px; color: var(--fg-muted); }
</style>
