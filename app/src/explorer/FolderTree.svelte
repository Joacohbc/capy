<script>
  import { listRowHeight } from "@/lib/viewport.js";
  // Folder-only view of the explorer tree (same tree.js model, rows and icons) for pickers. It
  // never calls `fs_watch`: that call replaces the watched set of the host, which belongs to the
  // space's explorer.
  import { invoke } from "@/lib/ipc.js";
  import { untrack } from "svelte";
  import { iconUrl } from "@/icons/icons.js";
  import { collapse, expand, flatten, parentOf, prune } from "@/explorer/tree.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";

  const ROW_HEIGHT = listRowHeight(26);
  const OVERSCAN = 10;

  let { root, host = null, selected = $bindable(null), showHidden = false, iconsReady = true, onEnter = () => {}, onError = () => {} } = $props();

  let expanded = $state(new Set());
  let listings = new Map();
  let version = $state(0);
  let scrollTop = $state(0);
  let viewHeight = $state(300);
  let el;

  const rows = $derived.by(() => {
    void version;
    return flatten(root, expanded, listings, (e) => e.is_dir && (showHidden || !e.name.startsWith(".")));
  });
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN));
  const end = $derived(Math.min(rows.length, Math.ceil((scrollTop + viewHeight) / ROW_HEIGHT) + OVERSCAN));
  const loaded = $derived((void version, listings.has(root)));

  async function load(dir) {
    try {
      listings.set(dir, await invoke("fs_list", { path: dir, host }));
      if (dir === root) onError("");
    } catch (e) {
      listings.set(dir, { entries: [], truncated: false });
      if (dir === root) onError(String(e));
    }
    version++;
  }

  const rootDir = $derived(root);
  $effect(() => {
    const dir = rootDir;
    untrack(() => {
      listings = new Map();
      expanded = new Set();
      selected = null;
      scrollTop = 0;
      if (el) el.scrollTop = 0;
      load(dir);
    });
  });

  async function toggle(row) {
    if (expanded.has(row.path)) {
      expanded = collapse(expanded, row.path);
      prune(listings, root, expanded);
      version++;
    } else {
      expanded = expand(expanded, row.path);
      await load(row.path);
    }
  }

  function select(row) {
    selected = row.path;
    toggle(row);
  }

  function onKeyDown(e) {
    const index = rows.findIndex((r) => r.path === selected);
    const row = rows[index];
    const move = (to) => {
      e.preventDefault();
      const next = rows[Math.max(0, Math.min(rows.length - 1, to))];
      if (!next) return;
      selected = next.path;
      const top = rows.indexOf(next) * ROW_HEIGHT;
      if (top < el.scrollTop) el.scrollTop = top;
      else if (top + ROW_HEIGHT > el.scrollTop + viewHeight) el.scrollTop = top + ROW_HEIGHT - viewHeight;
    };
    if (e.key === "ArrowDown") return move(index + 1);
    if (e.key === "ArrowUp") return move(index < 0 ? 0 : index - 1);
    if (e.key === "Backspace") { e.preventDefault(); return onEnter(parentOf(root)); }
    if (!row) return;
    if (e.key === "Enter" && !e.ctrlKey && !e.metaKey) { e.preventDefault(); return onEnter(row.path); }
    if (e.key === "ArrowRight" && !row.expanded) { e.preventDefault(); return toggle(row); }
    if (e.key === "ArrowLeft") {
      e.preventDefault();
      if (row.expanded) return toggle(row);
      return move(rows.findIndex((r) => r.path === parentOf(row.path)));
    }
  }

  export function focus() {
    el?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="tree" tabindex="0" role="tree" bind:this={el} bind:clientHeight={viewHeight} onscroll={() => (scrollTop = el.scrollTop)} onkeydown={onKeyDown}>
  <div class="spacer" style="height:{rows.length * ROW_HEIGHT}px">
    {#each rows.slice(start, end) as row, i (row.path)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="row"
        class:selected={row.path === selected}
        role="treeitem"
        tabindex="-1"
        aria-selected={row.path === selected}
        aria-expanded={row.expanded}
        style="top:{(start + i) * ROW_HEIGHT}px;padding-left:{10 + row.depth * 14}px"
        title={t("{path}\nDoble clic para entrar", { path: row.path })}
        onclick={() => select(row)}
        ondblclick={() => onEnter(row.path)}
      >
        <span class="chevron" class:open={row.expanded}><Icon name="chevronRight" size={12} /></span>
        {#if iconsReady}<img class="icon" src={iconUrl(row.name, { dir: true, expanded: row.expanded })} alt="" width="16" height="16" loading="lazy" />{/if}
        <span class="name" class:link={row.is_symlink}>{row.name}</span>
      </div>
    {/each}
  </div>
  {#if loaded && rows.length === 0}
    <div class="empty">{t("Sin subcarpetas")}</div>
  {:else if !loaded}
    <div class="empty">{t("Cargando carpetas…")}</div>
  {/if}
</div>

<style>
  .tree { position: relative; flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; outline: none; }
  .spacer { position: relative; }
  .row { position: absolute; left: 4px; right: 4px; height: var(--list-row, 26px); display: flex; align-items: center; gap: 6px; padding-right: 8px; border-radius: var(--radius-ctl); cursor: pointer; white-space: nowrap; }
  .row:hover { background: var(--bg-hover); }
  .row.selected { background: var(--bg-selected); }
  .tree:focus .row.selected { box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 60%, transparent); }
  .chevron { width: 12px; height: 12px; flex-shrink: 0; color: var(--fg-faint); transition: transform var(--ease); }
  .chevron.open { transform: rotate(90deg); }
  .icon { width: 16px; height: 16px; flex-shrink: 0; }
  .name { overflow: hidden; text-overflow: ellipsis; }
  .name.link { font-style: italic; }
  .empty { padding: 12px; color: var(--fg-muted); }
</style>
