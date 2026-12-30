<script>
  // The files agents point out in this Space, above the explorer's tree.
  import Icon from "@/lib/Icon.svelte";
  import { MARK_COLORS } from "@/control/marks.js";
  import { t, tn } from "@/lib/i18n.js";

  let { marks, onOpen, onRemove, onClear } = $props();

  let open = $state(true);
  const nameOf = (path) => path.split("/").pop();
</script>

<section class="marks">
  <header>
    <button class="toggle" aria-expanded={open} onclick={() => (open = !open)}>
      <span class="chevron" class:open><Icon name="chevronRight" size={12} /></span>
      {tn(marks.length, "1 archivo señalado", "{n} archivos señalados")}
    </button>
    <button class="clear" onclick={onClear}>{t("Quitar")}</button>
  </header>
  {#if open}
    <ul>
      {#each marks as mark (mark.path)}
        <li>
          <button class="mark" title={mark.path} onclick={() => onOpen(mark.path)}>
            <span class="dot" style="background:{MARK_COLORS[mark.color]}"></span>
            <span class="text"><span class="name">{nameOf(mark.path)}</span>{#if mark.note}<span class="note">{mark.note}</span>{/if}</span>
          </button>
          <button class="remove" title={t("Quitar")} onclick={() => onRemove(mark.path)}><Icon name="close" size={11} /></button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .marks { flex-shrink: 0; border-bottom: 1px solid var(--line); padding: 4px 0; font-size: 12px; }
  header, li, .mark, .toggle { display: flex; align-items: center; }
  header { padding: 0 10px; justify-content: space-between; gap: 6px; }
  button { background: none; border: 0; padding: 0; color: inherit; font: inherit; cursor: pointer; }
  .toggle { gap: 4px; min-width: 0; color: var(--fg-muted); }
  .chevron { display: flex; }
  .chevron.open { transform: rotate(90deg); }
  .clear, .remove { color: var(--fg-muted); flex-shrink: 0; }
  .clear:hover, .remove:hover { color: var(--fg); }
  ul { list-style: none; margin: 2px 0 0; padding: 0; max-height: 180px; overflow-y: auto; }
  li { padding: 2px 10px; gap: 6px; }
  li:hover { background: var(--bg-hover); }
  .mark { flex: 1; min-width: 0; gap: 8px; text-align: left; align-items: flex-start; }
  .dot { width: 8px; height: 8px; margin-top: 5px; border-radius: 50%; flex-shrink: 0; }
  .text { min-width: 0; display: flex; flex-direction: column; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .note { color: var(--fg-muted); font-size: 11px; overflow-wrap: anywhere; }
</style>
