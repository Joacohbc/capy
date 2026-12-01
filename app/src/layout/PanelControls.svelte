<script>
  import Icon from "../lib/Icon.svelte";

  let { preview = null, raw = null, wrap = null, zoomed = false, onZoom, onSplitRight, onSplitDown, onClose } = $props();
</script>

<div class="controls">
  {#if preview}<button class="text" title="Ver la vista previa en este panel" onclick={preview}><Icon name="eye" size={13} /> Vista previa</button>{/if}
  {#if raw}<button class="text" title="Ver el texto en este panel" onclick={raw}><Icon name="code" size={13} /> Raw</button>{/if}
  {#if wrap}<button class:on={wrap.on} title="Ajuste de línea" aria-pressed={wrap.on} onclick={wrap.toggle}><Icon name="wrap" size={14} /></button>{/if}
  {#if preview || raw || wrap}<span class="sep"></span>{/if}
  <button class:on={zoomed} title={zoomed ? "Restaurar (Alt+\\)" : "Maximizar (Alt+\\)"} onclick={onZoom}><Icon name={zoomed ? "minimize" : "maximize"} size={13} /></button>
  <button title="Dividir a la derecha" onclick={onSplitRight}><Icon name="split" size={14} /></button>
  <button title="Dividir abajo" onclick={onSplitDown}><Icon name="splitDown" size={14} /></button>
  <button title="Cerrar panel" onclick={onClose}><Icon name="close" size={14} /></button>
</div>

<style>
  .controls { display: flex; align-items: center; gap: 1px; flex-shrink: 0; }
  button { display: inline-flex; align-items: center; gap: 4px; height: 22px; min-width: 22px; justify-content: center; padding: 0 4px; background: none; border: 0; border-radius: var(--radius-chip); color: var(--fg-faint); font: inherit; font-size: 11px; cursor: pointer; transition: background var(--ease), color var(--ease); }
  button:hover { background: var(--bg-hover); color: var(--fg); }
  button.on { color: var(--accent); }
  .text { padding: 0 6px; }
  .sep { width: 1px; height: 14px; background: var(--line); margin: 0 3px; }
</style>
