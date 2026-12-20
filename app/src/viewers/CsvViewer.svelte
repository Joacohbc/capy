<script>
  import { onDestroy, tick, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { columnWidths, detectDelimiter, MAX_COLS, MAX_ROWS, parseDelimited } from "@/viewers/csv.js";
  import { t } from "@/lib/i18n.js";
  import { normalizeScrollView, restoreScrollTop, viewToSave } from "@/viewers/scrollAnchor.js";

  const ROW = 24;
  const GUTTER = 52;

  let { path, remoteHost = null, focused = false, relativePath, controls = null, onOpenText, onFocusRequest, viewState = null, onViewState = () => {} } = $props();

  // Saved scroll (panel `state.view`): the panel remounts on every tab switch.
  const savedView = normalizeScrollView(untrack(() => viewState));
  let restored = false;

  let table = $state.raw(null);
  let error = $state("");
  let host = $state();
  let scrollTop = $state(0);
  let viewHeight = $state(400);

  const header = $derived(table?.rows[0] ?? []);
  const body = $derived(table?.rows.slice(1) ?? []);
  const widths = $derived(table ? columnWidths(table.rows, table.columns) : []);
  const offsets = $derived(widths.reduce((acc, w) => [...acc, acc[acc.length - 1] + w], [GUTTER]));
  const totalWidth = $derived(offsets[offsets.length - 1] ?? 0);
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW) - 10));
  const end = $derived(Math.min(body.length, Math.ceil((scrollTop + viewHeight) / ROW) + 10));

  async function load() {
    try {
      const file = await invoke("file_read", { path, host: remoteHost });
      table = parseDelimited(file.text, detectDelimiter(file.text, path));
      error = "";
      // Only after the first load: a reload after an external change keeps the current scroll.
      if (!restored) {
        restored = true;
        await tick();
        scrollTop = restoreScrollTop(host, savedView.top);
      }
      return true;
    } catch (e) {
      // A failed reload keeps what was shown; the shell's banner says it is outdated.
      if (table) return false;
      error = e?.kind === "too_large" ? t("El archivo es demasiado grande para la tabla.") : String(e?.message ?? e?.kind ?? e);
      return false;
    }
  }

  onDestroy(() => {
    const view = viewToSave({ top: Math.round(scrollTop) }, savedView, restored);
    if (view) onViewState(view);
  });
</script>

<ViewerShell {path} {relativePath} {remoteHost} {focused} onLoad={load} {onFocusRequest} {controls} info={table ? t("{rows} filas × {cols} columnas", { rows: body.length, cols: table.columns }) + (table.truncated ? " " + t("(se muestran como máx. {rows} × {cols})", { rows: MAX_ROWS, cols: MAX_COLS }) : "") : ""}>
  {#snippet actions()}
  {/snippet}
  {#if error}
    <p class="error">{error}</p>
  {:else if table}
    <div class="grid" bind:this={host} bind:clientHeight={viewHeight} onscroll={() => (scrollTop = host.scrollTop)}>
      <div class="head" style="width:{totalWidth}px">
        <span class="cell num" style="width:{GUTTER}px"></span>
        {#each header as cell, c}<span class="cell" style="left:{offsets[c]}px;width:{widths[c]}px" title={cell}>{cell}</span>{/each}
      </div>
      <div class="rows" style="height:{body.length * ROW}px;width:{totalWidth}px">
        {#each body.slice(start, end) as row, i (start + i)}
          <div class="row" class:odd={(start + i) % 2} style="top:{(start + i) * ROW}px;width:{totalWidth}px">
            <span class="cell num" style="width:{GUTTER}px">{start + i + 1}</span>
            {#each row as cell, c}<span class="cell" style="left:{offsets[c]}px;width:{widths[c]}px" title={cell.length > 30 ? cell : null}>{cell}</span>{/each}
          </div>
        {/each}
      </div>
    </div>
  {/if}
</ViewerShell>

<style>
  .grid { position: absolute; inset: 0; overflow: auto; font-family: var(--font-mono); font-size: 12px; }
  .head { position: sticky; top: 0; z-index: 2; height: 26px; background: var(--bg-panel); border-bottom: 1px solid var(--border); font-weight: 600; }
  .rows { position: relative; }
  .row { position: absolute; left: 0; height: 24px; }
  .row.odd { background: color-mix(in srgb, var(--fg) 3%, transparent); }
  .row:hover { background: var(--bg-hover); }
  .cell { position: absolute; top: 0; height: 100%; display: flex; align-items: center; padding: 0 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; border-right: 1px solid color-mix(in srgb, var(--border) 60%, transparent); box-sizing: border-box; user-select: text; -webkit-user-select: text; }
  .cell::selection { background: color-mix(in srgb, var(--accent) 30%, transparent); }
  .head .cell { height: 26px; }
  .num { left: 0; position: sticky; justify-content: flex-end; color: var(--fg-muted); background: var(--bg-panel); z-index: 1; font-weight: normal; user-select: none; -webkit-user-select: none; }
  .error { color: var(--danger); padding: 12px; }
</style>
