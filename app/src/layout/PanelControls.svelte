<script>
  // Panel buttons. When the panel is narrow (container query on the panel chrome) they fold into
  // one "⋯" menu that stays visible, so the header never clips or wraps them.
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";

  let { preview = null, raw = null, wrap = null, attach = null, /** Of this kind of panel: `{ label, icon, run, disabled }`. */ before = [], compact = false, zoomed = false, floating = false, onFloat = null, onMove = null, onZoom, onSplitRight, onSplitDown, onClose } = $props();

  let menu = $state(null);

  const items = $derived([
    ...before,
    preview && { label: t("Vista previa"), icon: "eye", run: preview },
    raw && { label: t("Ver texto (raw)"), icon: "code", run: raw },
    wrap && { label: wrap.on ? t("Sin ajuste de línea") : t("Ajuste de línea"), icon: "wrap", run: wrap.toggle },
    attach && { label: t("Adjuntar archivos o imágenes para el agente"), icon: "paperclip", run: attach },
    !compact && onFloat && { label: floating ? t("Volver al layout") : t("Dejar flotante"), icon: floating ? "dock" : "float", run: onFloat },
    !compact && { label: zoomed ? t("Restaurar (Alt+\\)") : t("Maximizar (Alt+\\)"), icon: zoomed ? "minimize" : "maximize", run: onZoom },
    onMove && { label: t("Mover a…"), icon: "move", menu: true, run: (pos) => onMove({ right: pos.right, top: pos.top }) },
    !compact && { label: t("Dividir a la derecha"), icon: "split", run: onSplitRight },
    !compact && { label: t("Dividir abajo"), icon: "splitDown", run: onSplitDown },
    { label: t("Cerrar panel"), icon: "close", run: onClose },
  ].filter(Boolean));

  function openMenu(e) {
    const r = e.currentTarget.getBoundingClientRect();
    menu = menu ? null : { right: Math.max(8, window.innerWidth - r.right), top: r.bottom + 4 };
  }

  function moveAt(e) {
    const r = e.currentTarget.getBoundingClientRect();
    onMove?.({ right: Math.max(8, window.innerWidth - r.right), top: r.bottom + 4 });
  }

  function run(item) {
    const pos = menu;
    menu = null;
    item.run(pos);
  }
</script>

<svelte:window onmousedown={(e) => menu && !e.target.closest?.(".pc-menu, .pc-more") && (menu = null)} onkeydown={(e) => menu && e.key === "Escape" && (menu = null)} />

<div class="controls" class:compact>
  <div class="full">
    {#each before as item (item.label)}
      <button title={item.label} aria-label={item.label} disabled={item.disabled} onclick={item.run}><Icon name={item.icon} size={14} /></button>
    {/each}
    {#if before.length}<span class="sep"></span>{/if}
    {#if preview}<button class="text" title={t("Ver la vista previa en este panel")} onclick={preview}><Icon name="eye" size={13} /> {t("Vista previa")}</button>{/if}
    {#if raw}<button class="text" title={t("Ver el texto en este panel")} onclick={raw}><Icon name="code" size={13} /> Raw</button>{/if}
    {#if wrap}<button class:on={wrap.on} title={t("Ajuste de línea")} aria-pressed={wrap.on} onclick={wrap.toggle}><Icon name="wrap" size={14} /></button>{/if}
    {#if attach}<button title={t("Adjuntar archivos o imágenes para el agente")} onclick={attach}><Icon name="paperclip" size={13} /></button>{/if}
    {#if preview || raw || wrap || attach}<span class="sep"></span>{/if}
    {#if onFloat}<button class:on={floating} title={floating ? t("Volver al layout") : t("Dejar flotante")} onclick={onFloat}><Icon name={floating ? "dock" : "float"} size={14} /></button>{/if}
    <button class:on={zoomed} title={zoomed ? t("Restaurar (Alt+\\)") : t("Maximizar (Alt+\\)")} onclick={onZoom}><Icon name={zoomed ? "minimize" : "maximize"} size={13} /></button>
    {#if onMove}<button title={t("Mover a…")} aria-label={t("Mover a…")} aria-haspopup="menu" onclick={moveAt}><Icon name="move" size={14} /></button>{/if}
    <button title={t("Dividir a la derecha")} onclick={onSplitRight}><Icon name="split" size={14} /></button>
    <button title={t("Dividir abajo")} onclick={onSplitDown}><Icon name="splitDown" size={14} /></button>
    <button title={t("Cerrar panel")} onclick={onClose}><Icon name="close" size={14} /></button>
  </div>
  <button class="pc-more" class:on={!!menu} title={t("Acciones del panel")} onclick={openMenu}><Icon name="more" size={16} /></button>
</div>

{#if menu}
  <div class="pc-menu" style="right:{menu.right}px;top:{menu.top}px;max-width:calc(100vw - {menu.right + 8}px)">
    {#each items as item (item.label)}
      <button aria-haspopup={item.menu ? "menu" : null} disabled={item.disabled} onclick={() => run(item)}><Icon name={item.icon} size={14} /> {item.label}</button>
    {/each}
  </div>
{/if}

<style>
  .controls { display: flex; align-items: center; gap: 1px; flex-shrink: 0; }
  .full { display: flex; align-items: center; gap: 1px; }
  .pc-more { display: none; }
  .compact .full { display: none; }
  .compact .pc-more { display: inline-flex; }
  @container pane (max-width: 340px) {
    .full { display: none; }
    .pc-more { display: inline-flex; }
  }
  button { display: inline-flex; align-items: center; gap: 4px; height: 22px; min-width: 22px; justify-content: center; padding: 0 4px; background: none; border: 0; border-radius: var(--radius-chip); color: var(--fg-faint); font: inherit; font-size: 11px; cursor: pointer; transition: background var(--ease), color var(--ease); }
  button:hover { background: var(--bg-hover); color: var(--fg); }
  button:disabled { opacity: 0.4; cursor: default; }
  button:disabled:hover { background: none; color: inherit; }
  button.on { color: var(--accent); }
  .text { padding: 0 6px; }
  .sep { width: 1px; height: 14px; background: var(--line); margin: 0 3px; }
  .pc-menu { position: fixed; z-index: 200; display: flex; flex-direction: column; min-width: 190px; padding: 4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); }
  .pc-menu button { justify-content: flex-start; gap: 8px; height: 28px; padding: 0 8px; font-size: 12px; color: var(--fg); text-align: left; }
</style>
