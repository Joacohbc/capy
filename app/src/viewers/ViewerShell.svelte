<script>
  // Common chrome for viewers: header with file name, extra info and actions.
  import { onMount } from "svelte";
  import { iconUrl, loadIcons } from "../icons/icons.js";

  let { path, relativePath = path, info = "", actions = null, controls = null, children, onFocusRequest = () => {} } = $props();

  let iconSrc = $state(null);
  onMount(() => { loadIcons().then(() => (iconSrc = iconUrl(path.split("/").pop()))); });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="viewer" onmousedown={onFocusRequest}>
  <header>
    {#if iconSrc}<img src={iconSrc} alt="" width="16" height="16" />{/if}
    <span class="path" title={path}>{relativePath}</span>
    {#if info}<span class="info">{info}</span>{/if}
    <span class="spacer"></span>
    {#if actions}{@render actions()}{/if}
    {#if controls}{@render controls()}{/if}
  </header>
  <div class="body">{@render children()}</div>
</div>

<style>
  .viewer { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; min-height: 26px; padding: 0 4px 0 8px; border-bottom: 1px solid var(--border); background: var(--bg-panel); font-size: 12px; flex-shrink: 0; }
  .path { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .info { color: var(--fg-muted); font-size: 11px; white-space: nowrap; }
  .spacer { flex: 1; }
  header :global(button) { background: none; border: 1px solid transparent; color: var(--fg-muted); cursor: pointer; border-radius: 3px; padding: 1px 6px; font: inherit; font-size: 11px; }
  header :global(button:hover:not(:disabled)) { background: var(--bg-hover); color: var(--fg); }
  header :global(button.on) { border-color: var(--accent); color: var(--fg); }
  header :global(button:disabled) { opacity: 0.4; cursor: default; }
  .body { position: relative; flex: 1; min-height: 0; }
</style>
