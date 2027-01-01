<script>
  // Common panel chrome: name on the left, the panel's own controls on the right.
  import { onMount } from "svelte";
  import Icon from "@/lib/Icon.svelte";
  import PanelIcon from "@/layout/PanelIcon.svelte";
  import { t } from "@/lib/i18n.js";

  let { title, subtitle = "", subtitleIsPath = true, icon = null, secondaryIcon = null, focused = false, zoom = null, onZoom = () => {}, controls, children, onFocusRequest = () => {} } = $props();

  // WebKitGTK reports ~53px per mouse notch; trackpad pinches send small deltas that add up.
  const STEP_PIXELS = 50;

  let frame;
  let wheelAccumulator = 0;

  onMount(() => {
    // Capture phase and non-passive, so Ctrl+wheel zooms before the terminal or editor scrolls.
    const onWheel = (e) => {
      if (zoom === null || !e.ctrlKey || e.target?.closest?.("[data-zoom-self]")) return;
      e.preventDefault();
      e.stopPropagation();
      wheelAccumulator += e.deltaMode === 1 ? e.deltaY * 33 : e.deltaY;
      const steps = Math.trunc(wheelAccumulator / STEP_PIXELS);
      if (!steps) return;
      wheelAccumulator -= steps * STEP_PIXELS;
      onZoom(-steps);
    };
    frame.addEventListener("wheel", onWheel, { capture: true, passive: false });
    return () => frame.removeEventListener("wheel", onWheel, { capture: true });
  });
</script>

<div class="frame" bind:this={frame}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <header class:focused onmousedown={onFocusRequest}>
    <PanelIcon {icon} size={14} />
    <span class="title" title={subtitle || title}>{title}</span>
    {#if secondaryIcon}<img class="secondary" src={secondaryIcon} alt="" width="12" height="12" />{/if}
    {#if subtitle}<span class="subtitle" class:path={subtitleIsPath} title={subtitle}>{subtitle}</span>{/if}
    <span class="spacer"></span>
    {#if zoom !== null}
      <span class="zoom" class:changed={zoom !== 1} title={t("Zoom del panel (Ctrl+rueda del mouse)")}>
        <button aria-label={t("Alejar")} onclick={() => onZoom(-1)}><Icon name="zoomOut" size={12} /></button>
        <button class="value" title={t("Restablecer al 100%")} onclick={() => onZoom(0)}>{Math.round(zoom * 100)}%</button>
        <button aria-label={t("Acercar")} onclick={() => onZoom(1)}><Icon name="zoomIn" size={12} /></button>
      </span>
    {/if}
    {@render controls()}
  </header>
  <div class="body">{@render children()}</div>
</div>

<style>
  .frame { position: absolute; inset: 0; display: flex; flex-direction: column; container: pane / inline-size; }
  @container pane (max-width: 340px) {
    .zoom:not(.changed), .subtitle { display: none; }
  }
  header { display: flex; align-items: center; gap: 7px; height: 30px; padding: 0 6px 0 10px; flex-shrink: 0; border-bottom: 1px solid var(--line); font-size: 12px; color: var(--fg-muted); white-space: nowrap; overflow: hidden; }
  header.focused { color: var(--fg); }
  .title { font-weight: 600; overflow: hidden; text-overflow: ellipsis; min-width: 0; flex-shrink: 1; }
  .secondary { display: block; flex-shrink: 0; }
  .subtitle { font-family: var(--font-mono); font-size: 11px; color: var(--fg-faint); overflow: hidden; text-overflow: ellipsis; min-width: 0; flex-shrink: 2; }
  .subtitle.path { direction: rtl; text-align: left; }
  .spacer { flex: 1; }
  .body { position: relative; flex: 1; min-height: 0; }
  .zoom { display: inline-flex; align-items: center; flex-shrink: 0; color: var(--fg-faint); opacity: 0; transition: opacity var(--ease); }
  header:hover .zoom, .zoom.changed { opacity: 1; }
  .zoom button { display: grid; place-items: center; height: 20px; min-width: 20px; padding: 0 3px; border: 0; border-radius: var(--radius-chip); background: none; color: inherit; font: inherit; font-size: 11px; font-variant-numeric: tabular-nums; cursor: pointer; transition: background var(--ease), color var(--ease); }
  .zoom button:hover { background: var(--bg-hover); color: var(--fg); }
  .zoom .value { min-width: 38px; }
  .zoom.changed .value { color: var(--accent); }
</style>
