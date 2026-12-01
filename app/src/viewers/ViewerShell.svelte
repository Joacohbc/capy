<script>
  // Common chrome for viewers: header with file name, extra info and actions.
  import { onMount } from "svelte";
  import { iconUrl, loadIcons } from "../icons/icons.js";

  let { path, relativePath = path, info = "", actions = null, controls = null, children, onFocusRequest = () => {} } = $props();

  let iconSrc = $state(null);
  onMount(() => { loadIcons().then(() => (iconSrc = iconUrl(path.split("/").pop()))); });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="viewer" class:has-actions={!!actions} onmousedown={onFocusRequest}>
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
  .viewer { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); container: pane / inline-size; }
  /* One line: the name and the info shrink (info first, with an ellipsis); buttons never wrap. */
  header { display: flex; align-items: center; gap: 4px 8px; min-height: 30px; padding: 0 6px 0 10px; border-bottom: 1px solid var(--line); font-size: 12px; flex-shrink: 0; overflow: hidden; }
  header > :global(*) { flex-shrink: 0; }
  .path { flex: 0 1 auto; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 40px; }
  .info { flex: 0 100 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--fg-faint); font-size: 11px; white-space: nowrap; }
  .spacer { flex: 1 1 0; min-width: 0; }
  header :global(button) { background: none; border: 1px solid transparent; color: var(--fg-muted); cursor: pointer; border-radius: var(--radius-ctl); padding: 1px 6px; font: inherit; font-size: 11px; }
  header :global(button:hover:not(:disabled)) { background: var(--bg-hover); color: var(--fg); }
  header :global(button.on) { background: var(--bg-selected); color: var(--fg); }
  header :global(button:disabled) { opacity: 0.4; cursor: default; }
  /* With their own actions in the header, the panel buttons fold into "⋯" earlier. */
  @container pane (max-width: 520px) {
    .viewer.has-actions header :global(.full) { display: none; }
    .viewer.has-actions header :global(.pc-more) { display: inline-flex; }
  }
  @container pane (max-width: 400px) {
    header { gap: 2px; padding-left: 8px; }
    header :global(button) { padding: 1px 4px; }
  }
  .body { position: relative; flex: 1; min-height: 0; }
</style>
