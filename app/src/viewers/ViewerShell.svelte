<script>
  // Common chrome for viewers: header with file name, extra info and actions. With `onLoad` the
  // shell also keeps the view in step with the disk (lib/freshness.js) and shows the
  // "file changed" banner when a reload fails.
  import { onMount, untrack } from "svelte";
  import { iconUrl, loadIcons } from "@/icons/icons.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { invoke, listen } from "@/lib/ipc.js";
  import { createFileTracker, throttle } from "@/lib/freshness.js";

  const STEP_PIXELS = 50;

  let { path, relativePath = path, info = "", zoom = null, isBare = false, onZoom = () => {}, actions = null, controls = null, children, onFocusRequest = () => {}, onLoad = null, remoteHost = null, focused = false, reloadDelay = 0 } = $props();

  let iconSrc = $state(null);
  let header;
  let viewer;
  let wheelAccumulator = 0;
  let stale = $state(false);
  let tracker = null;
  const recheck = throttle(() => tracker?.check());

  $effect(() => {
    if (focused) untrack(recheck);
  });

  /** Reloads through the tracker (so a success clears the banner); `options` go to `onLoad`. */
  export function refresh(options) {
    return tracker?.refresh(options);
  }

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
    if (onLoad) {
      tracker = createFileTracker({
        path: () => path,
        host: () => remoteHost,
        load: (options) => onLoad(options),
        onStale: (value) => (stale = value),
        delay: () => reloadDelay,
        invoke,
        listen,
      });
      tracker.refresh();
    }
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
      tracker?.stop();
      tracker = null;
      resize.disconnect();
      content.disconnect();
      viewer.removeEventListener("wheel", onWheel, { capture: true });
    };
  });
</script>

<svelte:window onfocus={recheck} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="viewer" class:bare={isBare} bind:this={viewer} onmousedown={onFocusRequest}>
  <header bind:this={header} hidden={isBare}>
    {#if iconSrc}<img src={iconSrc} alt="" width="16" height="16" />{/if}
    <span class="path" title={path}>{relativePath}</span>
    {#if info}<span class="info">{info}</span>{/if}
    <span class="spacer"></span>
    {#if zoom !== null}
      <span class="zoom minor" class:changed={zoom !== 1} title={t("Zoom del panel (Ctrl+rueda del mouse)")}>
        <button aria-label={t("Alejar")} onclick={() => onZoom(-1)}><Icon name="zoomOut" size={12} /></button>
        <button class="value" title={t("Restablecer al 100%")} onclick={() => onZoom(0)}>{Math.round(zoom * 100)}%</button>
        <button aria-label={t("Acercar")} onclick={() => onZoom(1)}><Icon name="zoomIn" size={12} /></button>
      </span>
    {/if}
    {#if actions}{@render actions()}{/if}
    {#if controls}{@render controls()}{/if}
  </header>
  {#if stale}
    <div class="banner" role="status">
      <span>{t("El archivo cambió en disco: estás viendo una versión anterior.")}</span>
      <button onclick={() => tracker?.refresh()}>{t("Refrescar")}</button>
    </div>
  {/if}
  <div class="body">{@render children()}</div>
</div>

<style>
  .viewer { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); container: pane / inline-size; }
  /* One line: the name and the info shrink (info first, with an ellipsis); buttons never wrap. */
  header { display: flex; align-items: center; gap: 4px 8px; min-height: 30px; padding: 0 6px 0 10px; border-bottom: 1px solid var(--line); font-size: 12px; flex-shrink: 0; overflow: hidden; }
  header[hidden] { display: none; }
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
  .banner { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; flex-shrink: 0; padding: 4px 10px; background: color-mix(in srgb, var(--warning) 18%, var(--bg-panel)); border-bottom: 1px solid var(--warning); font-size: 12px; }
  .banner span { flex: 1; min-width: 160px; }
  .banner button { background: var(--bg-selected); border: 1px solid var(--border); border-radius: var(--radius-ctl); padding: 2px 10px; color: var(--fg); font: inherit; cursor: pointer; }
  .banner button:hover { background: var(--bg-hover); }
  .body { position: relative; flex: 1; min-height: 0; }
  /* Inside another panel it takes the height of its content, up to the room it has. */
  .viewer.bare { position: relative; inset: auto; min-height: 0; }
  .viewer.bare .body { display: flex; flex-direction: column; flex: 0 1 auto; }
  .viewer.bare .body > :global(.scroll) { position: relative; inset: auto; flex: 0 1 auto; min-height: 0; }
</style>
