<script>
  // «Mover a…»: the bar, a new tab and the other tabs of the Space, placed by its right corner.
  import PanelIcon from "@/layout/PanelIcon.svelte";
  import { t } from "@/lib/i18n.js";

  let { targets = [], at = { right: 8, top: 8 }, labelFor = () => "", iconOf = () => null, onPick = () => {}, onClose = () => {} } = $props();

  let menuEl;
  const previous = document.activeElement;

  const right = $derived(Math.max(8, at?.right ?? 8));
  const top = $derived(Math.max(8, at?.top ?? 8));

  function labelOf(entry) {
    if (entry.id === "pinned") return t("Fijar en la barra lateral");
    if (entry.id === "unpin") return t("Quitar de la barra");
    if (entry.id === "newTab") return t("Pestaña nueva");
    return labelFor(entry.tab);
  }

  function iconFor(entry) {
    if (entry.id === "pinned") return { name: "pin" };
    if (entry.id === "unpin") return { name: "pinOff" };
    if (entry.id === "newTab") return { name: "plus" };
    return iconOf(entry.tab) ?? { name: "panel" };
  }

  function focusFirst(node) {
    node.querySelector('button[role="menuitem"]')?.focus();
  }

  function keys(e) {
    const items = [...e.currentTarget.querySelectorAll('button[role="menuitem"]')];
    if (!items.length) return;
    const index = items.indexOf(document.activeElement);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      e.stopPropagation();
      const step = e.key === "ArrowDown" ? 1 : -1;
      items[(Math.max(0, index) + step + items.length) % items.length].focus();
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      e.stopPropagation();
      items[e.key === "Home" ? 0 : items.length - 1].focus();
    } else if (e.key === "Enter" || e.key === " ") {
      if (index < 0) return;
      e.preventDefault();
      e.stopPropagation();
      onPick(targets[index].target);
    } else if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      e.stopPropagation();
      // A note or a viewer does not ask for the focus again by itself.
      if (previous?.isConnected) previous.focus({ preventScroll: true });
      onClose();
    }
  }

  function outside(e) {
    if (!menuEl || (e.target instanceof Node && menuEl.contains(e.target))) return;
    onClose();
  }
</script>

<svelte:window onmousedown={outside} />

<div
  class="pc-menu"
  bind:this={menuEl}
  use:focusFirst
  role="menu"
  tabindex="-1"
  style="right:{right}px;top:{top}px;min-width:min(190px, calc(100vw - {right + 8}px));max-width:calc(100vw - {right + 8}px);max-height:min(60vh, calc(100vh - {top + 8}px))"
  onkeydown={keys}
  onmousedown={(e) => e.stopPropagation()}
>
  {#each targets as entry (entry.id)}
    <button role="menuitem" onclick={() => onPick(entry.target)}>
      <PanelIcon icon={iconFor(entry)} size={14} />
      <span class="label">{labelOf(entry)}</span>
    </button>
  {/each}
</div>

<style>
  .pc-menu { position: fixed; z-index: 200; display: flex; flex-direction: column; min-width: min(190px, calc(100vw - 16px)); box-sizing: border-box; padding: 4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); overflow-y: auto; }
  button { display: flex; align-items: center; justify-content: flex-start; gap: 8px; flex-shrink: 0; width: 100%; min-width: 0; height: 28px; padding: 0 8px; background: none; border: 0; border-radius: var(--radius-chip); color: var(--fg); font: inherit; font-size: 12px; text-align: left; cursor: pointer; transition: background var(--ease), color var(--ease); }
  button:hover, button:focus-visible { background: var(--bg-hover); outline: none; }
  .label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
