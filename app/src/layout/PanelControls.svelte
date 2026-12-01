<script>
  // Panel buttons. When the panel is narrow (container query on the panel chrome) they fold into
  // one "⋯" menu that stays visible, so the header never clips or wraps them.
  import Icon from "../lib/Icon.svelte";

  let { preview = null, raw = null, wrap = null, zoomed = false, floating = false, onFloat = null, onZoom, onSplitRight, onSplitDown, onClose } = $props();

  let menu = $state(null);

  const items = $derived([
    preview && { label: "Vista previa", icon: "eye", run: preview },
    raw && { label: "Ver texto (raw)", icon: "code", run: raw },
    wrap && { label: wrap.on ? "Sin ajuste de línea" : "Ajuste de línea", icon: "wrap", run: wrap.toggle },
    onFloat && { label: floating ? "Volver al layout" : "Dejar flotante", icon: floating ? "dock" : "float", run: onFloat },
    { label: zoomed ? "Restaurar (Alt+\\)" : "Maximizar (Alt+\\)", icon: zoomed ? "minimize" : "maximize", run: onZoom },
    { label: "Dividir a la derecha", icon: "split", run: onSplitRight },
    { label: "Dividir abajo", icon: "splitDown", run: onSplitDown },
    { label: "Cerrar panel", icon: "close", run: onClose },
  ].filter(Boolean));

  function openMenu(e) {
    const r = e.currentTarget.getBoundingClientRect();
    menu = menu ? null : { right: Math.max(8, window.innerWidth - r.right), top: r.bottom + 4 };
  }

  function run(item) {
    menu = null;
    item.run();
  }
</script>

<svelte:window onmousedown={(e) => menu && !e.target.closest?.(".pc-menu, .pc-more") && (menu = null)} onkeydown={(e) => menu && e.key === "Escape" && (menu = null)} />

<div class="controls">
  <div class="full">
    {#if preview}<button class="text" title="Ver la vista previa en este panel" onclick={preview}><Icon name="eye" size={13} /> Vista previa</button>{/if}
    {#if raw}<button class="text" title="Ver el texto en este panel" onclick={raw}><Icon name="code" size={13} /> Raw</button>{/if}
    {#if wrap}<button class:on={wrap.on} title="Ajuste de línea" aria-pressed={wrap.on} onclick={wrap.toggle}><Icon name="wrap" size={14} /></button>{/if}
    {#if preview || raw || wrap}<span class="sep"></span>{/if}
    {#if onFloat}<button class:on={floating} title={floating ? "Volver al layout" : "Dejar flotante"} onclick={onFloat}><Icon name={floating ? "dock" : "float"} size={14} /></button>{/if}
    <button class:on={zoomed} title={zoomed ? "Restaurar (Alt+\\)" : "Maximizar (Alt+\\)"} onclick={onZoom}><Icon name={zoomed ? "minimize" : "maximize"} size={13} /></button>
    <button title="Dividir a la derecha" onclick={onSplitRight}><Icon name="split" size={14} /></button>
    <button title="Dividir abajo" onclick={onSplitDown}><Icon name="splitDown" size={14} /></button>
    <button title="Cerrar panel" onclick={onClose}><Icon name="close" size={14} /></button>
  </div>
  <button class="pc-more" class:on={!!menu} title="Acciones del panel" onclick={openMenu}><Icon name="more" size={16} /></button>
</div>

{#if menu}
  <div class="pc-menu" style="right:{menu.right}px;top:{menu.top}px">
    {#each items as item (item.label)}
      <button onclick={() => run(item)}><Icon name={item.icon} size={14} /> {item.label}</button>
    {/each}
  </div>
{/if}

<style>
  .controls { display: flex; align-items: center; gap: 1px; flex-shrink: 0; }
  .full { display: flex; align-items: center; gap: 1px; }
  .pc-more { display: none; }
  @container pane (max-width: 340px) {
    .full { display: none; }
    .pc-more { display: inline-flex; }
  }
  button { display: inline-flex; align-items: center; gap: 4px; height: 22px; min-width: 22px; justify-content: center; padding: 0 4px; background: none; border: 0; border-radius: var(--radius-chip); color: var(--fg-faint); font: inherit; font-size: 11px; cursor: pointer; transition: background var(--ease), color var(--ease); }
  button:hover { background: var(--bg-hover); color: var(--fg); }
  button.on { color: var(--accent); }
  .text { padding: 0 6px; }
  .sep { width: 1px; height: 14px; background: var(--line); margin: 0 3px; }
  .pc-menu { position: fixed; z-index: 200; display: flex; flex-direction: column; min-width: 190px; padding: 4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); }
  .pc-menu button { justify-content: flex-start; gap: 8px; height: 28px; padding: 0 8px; font-size: 12px; color: var(--fg); white-space: nowrap; }
</style>
