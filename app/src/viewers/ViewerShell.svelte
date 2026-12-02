<script>
  // Common chrome for viewers: header with file name, extra info and actions.
  import { onMount } from "svelte";
  import { iconUrl, loadIcons } from "@/icons/icons.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";

  const STEP_PIXELS = 50;

  let { path, relativePath = path, info = "", zoom = null, onZoom = () => {}, actions = null, controls = null, children, onFocusRequest = () => {} } = $props();

  let iconSrc = $state(null);
  let header;
  let viewer;
  let wheelAccumulator = 0;

  // Fold steps, applied one at a time until the header fits: action labels become icons, the
  // panel buttons go into "⋯", then secondary actions (class "minor") hide. Measured rather than
  // tied to a width, because labels change with the language and with counts like History · 48.
  const FOLDS = ["fold-labels", "fold-controls", "fold-minor"];

  function fit() {
    if (!header) return;
    header.classList.remove(...FOLDS);
    for (const step of FOLDS) {
      if (header.scrollWidth <= header.clientWidth) return;
      header.classList.add(step);
    }
  }

  onMount(() => {
    loadIcons().then(() => (iconSrc = iconUrl(path.split("/").pop())));
    let queued = false;
    const schedule = () => {
      if (queued) return;
      queued = true;
      requestAnimationFrame(() => { queued = false; fit(); });
    };
    const resize = new ResizeObserver(schedule);
    resize.observe(header);
    const content = new MutationObserver(schedule);
    content.observe(header, { childList: true, subtree: true, characterData: true });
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
    viewer.addEventListener("wheel", onWheel, { capture: true, passive: false });
    return () => {
      resize.disconnect();
      content.disconnect();
      viewer.removeEventListener("wheel", onWheel, { capture: true });
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="viewer" bind:this={viewer} onmousedown={onFocusRequest}>
  <header bind:this={header}>
    {#if iconSrc}<img src={iconSrc} alt="" width="16" height="16" />{/if}
    <span class="path" title={path}>{relativePath}</span>
    {#if info}<span class="info">{info}</span>{/if}
    <span class="spacer"></span>
    {#if zoom !== null}
      <span class="zoom minor" class:changed={zoom !== 1} title={t("Zoom del panel (Ctrl+rueda del mouse)")}>
        <button aria-label={t("Alejar")} onclick={() => onZoom(-1)}><Icon name="unstage" size={12} /></button>
        <button class="value" title={t("Restablecer al 100%")} onclick={() => onZoom(0)}>{Math.round(zoom * 100)}%</button>
        <button aria-label={t("Acercar")} onclick={() => onZoom(1)}><Icon name="plus" size={12} /></button>
      </span>
    {/if}
    {#if actions}{@render actions()}{/if}
    {#if controls}{@render controls()}{/if}
  </header>
  <div class="body">{@render children()}</div>
</div>

<style>
  .viewer { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); container: pane / inline-size; }
  /* One line: the name and the info shrink (info first, with an ellipsis); buttons never wrap. */
  header { display: flex; align-items: center; gap: 4px 8px; min-height: 30px; padding: 0 6px 0 10px; border-bottom: 1px solid var(--line); font-size: 12px; flex-shrink: 0; overflow: hidden; }
  header > :global(*) { flex-shrink: 0; }
  .path { flex: 0 1 auto; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 48px; }
  .info { flex: 0 100 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--fg-faint); font-size: 11px; white-space: nowrap; }
  .spacer { flex: 1 1 0; min-width: 0; }
  header :global(button) { background: none; border: 1px solid transparent; color: var(--fg-muted); cursor: pointer; border-radius: var(--radius-ctl); padding: 1px 6px; font: inherit; font-size: 11px; }
  header :global(button:hover:not(:disabled)) { background: var(--bg-hover); color: var(--fg); }
  header :global(button.on) { background: var(--bg-selected); color: var(--fg); }
  header :global(button:disabled) { opacity: 0.4; cursor: default; }
  .zoom { display: inline-flex; align-items: center; flex-shrink: 0; color: var(--fg-faint); opacity: 0; transition: opacity var(--ease); }
  header:hover .zoom, .zoom.changed { opacity: 1; }
  .zoom button { display: grid; place-items: center; height: 20px; min-width: 20px; padding: 0 3px; border: 0; border-radius: var(--radius-chip); background: none; color: inherit; font: inherit; font-size: 11px; font-variant-numeric: tabular-nums; cursor: pointer; transition: background var(--ease), color var(--ease); }
  .zoom button:hover { background: var(--bg-hover); color: var(--fg); }
  .zoom .value { min-width: 38px; }
  .zoom.changed .value { color: var(--accent); }
  header:global(.fold-labels) :global(.lbl) { display: none; }
  header:global(.fold-controls) :global(.full) { display: none; }
  header:global(.fold-controls) :global(.pc-more) { display: inline-flex; }
  header:global(.fold-minor) :global(.minor:not(.changed)) { display: none; }
  @container pane (max-width: 400px) {
    header { gap: 2px; padding-left: 8px; }
    header :global(button) { padding: 1px 4px; }
  }
  .body { position: relative; flex: 1; min-height: 0; }
</style>
