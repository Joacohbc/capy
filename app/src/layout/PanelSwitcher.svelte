<script>
  // Compact view (capy-web on a phone): only the focused panel is drawn, this row picks it.
  import { t } from "@/lib/i18n.js";

  let { panels, focus, labelOf, onSelect } = $props();
</script>

<div class="switcher" role="tablist" aria-label={t("Paneles de la pestaña")}>
  {#each panels as p (p.id)}
    <button type="button" role="tab" aria-selected={p.id === focus} class:on={p.id === focus} onclick={() => onSelect(p.id)}>{labelOf(p)}</button>
  {/each}
</div>

<style>
  .switcher { display: flex; flex-shrink: 0; gap: 4px; padding: 0 var(--gap) var(--gap); overflow-x: auto; scrollbar-width: none; }
  .switcher::-webkit-scrollbar { display: none; }
  button { flex: 1 0 auto; max-width: 60vw; height: 36px; padding: 0 12px; background: none; border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg-muted); font: inherit; font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: pointer; }
  button.on { background: var(--bg-selected); color: var(--fg); }
</style>
