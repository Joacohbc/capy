<script>
  import Icon from "@/lib/Icon.svelte";
  import { iconUrl } from "@/icons/icons.js";
  import { buildCompareTree, flattenCompareTree } from "@/git/batch.js";

  /** Changed files as a folder tree, styled like the Explorer (compact folders, Material icons). */
  let { files = [], filter = "", iconsReady = false, activeKey = null, stats = true, onOpen = () => {} } = $props();

  let collapsed = $state(new Set());
  const rows = $derived(flattenCompareTree(buildCompareTree(files, filter), collapsed));

  function toggle(dirKey) {
    const next = new Set(collapsed);
    if (next.has(dirKey)) next.delete(dirKey);
    else next.add(dirKey);
    collapsed = next;
  }

  const lastSegment = (name) => name.slice(name.lastIndexOf("/") + 1);
</script>

{#each rows as row (row.key)}
  {#if row.kind === "dir"}
    <div class="row" style="padding-left:{4 + row.depth * 14}px" role="button" tabindex="-1" title={row.dirKey} onclick={() => toggle(row.dirKey)} onkeydown={() => {}}>
      <span class="chevron" class:open={!row.collapsed}><Icon name="chevronRight" size={12} /></span>
      {#if iconsReady}<img class="icon" src={iconUrl(lastSegment(row.name), { dir: true, expanded: !row.collapsed })} alt="" width="16" height="16" />{/if}
      <span class="name">{row.name}</span>
      <span class="spacer"></span>
      <span class="count">{row.count}</span>
    </div>
  {:else}
    {@const f = row.file}
    <div
      class="row"
      class:active={activeKey === row.fileKey}
      style="padding-left:{22 + row.depth * 14}px"
      role="button"
      tabindex="-1"
      title={f.orig ? `${f.orig} → ${f.path}` : f.path}
      onclick={() => onOpen(f, row)}
      onkeydown={() => {}}
    >
      {#if iconsReady}<img class="icon" src={iconUrl(row.name)} alt="" width="16" height="16" />{/if}
      <span class="name" class:deleted={f.status === "D"}>{row.name}</span>
      <span class="spacer"></span>
      {#if stats && (f.additions || f.deletions)}
        <span class="stat">
          {#if f.additions}<span class="adds">+{f.additions}</span>{/if}
          {#if f.deletions}<span class="dels">-{f.deletions}</span>{/if}
        </span>
      {/if}
      <span class="status s{f.status}">{f.status}</span>
    </div>
  {/if}
{/each}

<style>
  .row { display: flex; align-items: center; gap: 6px; height: var(--list-row, 24px); padding-right: 8px; width: max-content; min-width: 100%; box-sizing: border-box; border-radius: var(--radius-ctl); cursor: pointer; white-space: nowrap; }
  .row:hover { background: var(--bg-hover); }
  .row.active { background: var(--bg-selected); }
  .chevron { width: 12px; height: 12px; flex-shrink: 0; color: var(--fg-faint); transition: transform var(--ease); }
  .chevron.open { transform: rotate(90deg); }
  .icon { width: 16px; height: 16px; flex-shrink: 0; }
  .name { font-size: 12px; }
  .name.deleted { text-decoration: line-through; color: var(--fg-muted); }
  .spacer { flex: 1; min-width: 12px; }
  .count { font-size: 10px; color: var(--fg-faint); font-variant-numeric: tabular-nums; }
  .stat { display: inline-flex; gap: 3px; font-size: 10px; font-family: var(--font-mono); font-variant-numeric: tabular-nums; flex-shrink: 0; }
  .adds { color: var(--git-added, #73c991); }
  .dels { color: var(--git-deleted, #c74e39); }
  .status { font-size: 10px; font-weight: 600; width: 10px; text-align: center; flex-shrink: 0; color: var(--git-modified, #e2c08d); }
  .status.sA, .status.sR, .status.sC { color: var(--git-added, #73c991); }
  .status.sD { color: var(--git-deleted, #c74e39); }
</style>
