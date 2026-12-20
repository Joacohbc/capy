<script>
  // JSON as a foldable tree: only the open part is flattened (capped rows) and only the rows on screen are drawn.
  import { onDestroy, tick, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { writeText } from "@/lib/clipboard.js";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { MAX_JSON_ROWS, expandedTo, flatten, formatJson, initialExpanded, parseJson, scalarText } from "@/viewers/json.js";
  import { t } from "@/lib/i18n.js";
  import { normalizeScrollView, sameView } from "@/viewers/scrollAnchor.js";

  const ROW = 22;
  const INDENT = 14;
  const EXPAND_ALL_DEPTH = 64;
  /** Open branches kept in the panel state; a larger set (e.g. "expand all" on a big file) is not saved. */
  const MAX_SAVED_EXPANDED = 500;

  let { path, remoteHost = null, focused = false, relativePath, controls = null, onFocusRequest, onNotice = () => {}, viewState = null, onViewState = () => {} } = $props();

  // Saved scroll + open branches (panel `state.view`): the panel remounts on every tab switch.
  const savedView = normalizeScrollView(untrack(() => viewState), { maxExpanded: MAX_SAVED_EXPANDED });
  let restored = false;

  let root = $state.raw(undefined);
  let error = $state(null);
  let expanded = $state.raw(savedView.expanded ? new Set(savedView.expanded) : initialExpanded());
  let host = $state();
  let scrollTop = $state(0);
  let viewHeight = $state(400);

  const tree = $derived(root === undefined ? { rows: [], truncated: false } : flatten(root, expanded));
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW) - 10));
  const end = $derived(Math.min(tree.rows.length, Math.ceil((scrollTop + viewHeight) / ROW) + 10));

  async function load() {
    try {
      const file = await invoke("file_read", { path, host: remoteHost });
      const parsed = parseJson(file.text);
      error = parsed.error ?? null;
      root = parsed.error ? undefined : parsed.value;
      // Only after the first load: a reload after an external change keeps the current scroll.
      if (!restored && root !== undefined) {
        restored = true;
        await tick();
        if (host && savedView.top) scrollTop = host.scrollTop = savedView.top;
      }
      return true;
    } catch (e) {
      // A failed reload keeps what was shown; the shell's banner says it is outdated.
      if (root !== undefined) return false;
      root = undefined;
      error = { message: String(e?.message ?? e?.kind ?? e) };
      return false;
    }
  }

  onDestroy(() => {
    const view = { top: Math.round(scrollTop), ...(expanded.size <= MAX_SAVED_EXPANDED && !sameView([...expanded], [...initialExpanded()]) ? { expanded: [...expanded] } : {}) };
    if (!sameView(view, savedView)) onViewState(view);
  });

  function toggle(row) {
    if (row.size === undefined || !row.size) return;
    const next = new Set(expanded);
    if (next.has(row.path)) next.delete(row.path);
    else next.add(row.path);
    expanded = next;
  }

  async function copyFormatted() {
    try {
      await writeText(formatJson(root));
      onNotice(t("JSON formateado copiado."));
    } catch (e) {
      onNotice(String(e));
    }
  }

  const keyText = (row) => (row.key === null ? "" : typeof row.key === "number" ? String(row.key) : JSON.stringify(row.key));
  const summary = (row) => (row.kind === "array" ? (row.size ? `[ ${row.size} ]` : "[]") : row.size ? `{ ${row.size} }` : "{}");

  const info = $derived(
    error ? t("JSON inválido") : tree.truncated ? t("se muestran las primeras {n} filas", { n: MAX_JSON_ROWS }) : "",
  );
</script>

<ViewerShell {path} {relativePath} {remoteHost} {focused} onLoad={load} {onFocusRequest} {controls} {info}>
  {#snippet actions()}
    <button disabled={root === undefined} onclick={() => (expanded = expandedTo(root, EXPAND_ALL_DEPTH))}>{t("Expandir todo")}</button>
    <button disabled={root === undefined} onclick={() => (expanded = initialExpanded())}>{t("Plegar todo")}</button>
    <button class="minor" disabled={root === undefined} onclick={copyFormatted}>{t("Copiar formateado")}</button>
  {/snippet}
  {#if error}
    <p class="error">
      {#if error.line}{t("JSON inválido en la línea {line}, columna {col}: {message}", error)}{:else}{error.message}{/if}
    </p>
  {:else}
    <div class="tree" bind:this={host} bind:clientHeight={viewHeight} onscroll={() => (scrollTop = host.scrollTop)}>
      <div class="rows" role="tree" style="height:{tree.rows.length * ROW}px">
        {#each tree.rows.slice(start, end) as row, i (row.path)}
          <div
            class="row"
            class:branch={row.size !== undefined}
            style="top:{(start + i) * ROW}px;padding-left:{8 + row.depth * INDENT}px"
            role="treeitem"
            aria-level={row.depth + 1}
            aria-selected="false"
            aria-expanded={row.size ? row.open : undefined}
            tabindex={row.size !== undefined ? 0 : -1}
            onclick={() => toggle(row)}
            onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), toggle(row))}
          >
            <span class="twisty">{row.size ? (row.open ? "▾" : "▸") : ""}</span>
            {#if row.key !== null}<span class="key">{keyText(row)}</span><span class="colon">:</span>{/if}
            {#if row.size !== undefined}
              <span class="summary">{summary(row)}</span>
            {:else}
              <span class="value {row.kind}" title={row.kind === "string" && row.value.length > 80 ? row.value : null}>{scalarText(row)}</span>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  {/if}
</ViewerShell>

<style>
  .tree { position: absolute; inset: 0; overflow: auto; font-family: var(--font-mono); font-size: 12px; }
  .rows { position: relative; min-width: 100%; }
  .row { position: absolute; left: 0; right: 0; height: 22px; display: flex; align-items: center; gap: 4px; white-space: nowrap; box-sizing: border-box; user-select: text; -webkit-user-select: text; }
  .row.branch { cursor: pointer; }
  .row:hover { background: var(--bg-hover); }
  .row:focus-visible { outline: 1px solid var(--line-focus); outline-offset: -1px; }
  .twisty { width: 12px; flex: none; color: var(--fg-muted); font-size: 11px; user-select: none; -webkit-user-select: none; }
  .key { color: var(--accent-text); }
  .colon, .summary { color: var(--fg-muted); }
  .value { overflow: hidden; text-overflow: ellipsis; }
  .value.string { color: var(--success); }
  .value.number { color: var(--warning); }
  .value.boolean, .value.null { color: var(--accent); }
  .error { color: var(--danger); padding: 12px; white-space: pre-wrap; }
</style>
