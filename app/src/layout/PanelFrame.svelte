<script>
  // Common panel chrome: name on the left, the panel's own controls on the right.
  import { onMount } from "svelte";
  import { iconUrl, loadIcons } from "../icons/icons.js";
  import Icon from "../lib/Icon.svelte";

  let { title, subtitle = "", iconFile = null, iconName = null, agentIcon = null, focused = false, controls, children, onFocusRequest = () => {} } = $props();

  let iconSrc = $state(null);
  onMount(() => { if (iconFile) loadIcons().then(() => (iconSrc = iconUrl(iconFile))); });
</script>

<div class="frame">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <header class:focused onmousedown={onFocusRequest}>
    {#if agentIcon}<img src={agentIcon} alt="" width="14" height="14" />{:else if iconSrc}<img src={iconSrc} alt="" width="14" height="14" />{:else if iconName}<Icon name={iconName} size={14} />{/if}
    <span class="title" title={subtitle || title}>{title}</span>
    {#if subtitle}<span class="subtitle" title={subtitle}>{subtitle}</span>{/if}
    <span class="spacer"></span>
    {@render controls()}
  </header>
  <div class="body">{@render children()}</div>
</div>

<style>
  .frame { position: absolute; inset: 0; display: flex; flex-direction: column; }
  header { display: flex; align-items: center; gap: 6px; height: 26px; padding: 0 4px 0 8px; flex-shrink: 0; background: var(--bg-panel); border-bottom: 1px solid var(--border); font-size: 12px; color: var(--fg-muted); white-space: nowrap; overflow: hidden; }
  header.focused { color: var(--fg); }
  .title { font-weight: 600; overflow: hidden; text-overflow: ellipsis; min-width: 0; flex-shrink: 1; }
  .subtitle { font-family: var(--font-mono); font-size: 11px; color: var(--fg-muted); overflow: hidden; text-overflow: ellipsis; min-width: 0; flex-shrink: 2; direction: rtl; text-align: left; }
  .spacer { flex: 1; }
  .body { position: relative; flex: 1; min-height: 0; }
</style>
