<script>
  // Mounts a plugin's sidebar section while visible; unmounting stops its timers (no work while hidden).
  import { onDestroy } from "svelte";
  import { createApi } from "./host.js";

  let { section, visible = true, hooks, header } = $props();

  let host = $state();
  let mounted = null;

  function mount() {
    const { api, dispose } = createApi(section.plugin, hooks, header);
    let cleanup = null;
    try {
      cleanup = section.module.mount?.(section.id, host, api) ?? null;
    } catch (e) {
      hooks.notice(`plugin ${section.plugin.id}: ${e?.message ?? e}`);
    }
    mounted = () => {
      try { if (typeof cleanup === "function") cleanup(); } catch {}
      dispose();
      host?.replaceChildren();
    };
  }

  function unmount() {
    mounted?.();
    mounted = null;
  }

  $effect(() => {
    if (visible && host && !mounted) mount();
    else if (!visible && mounted) unmount();
  });

  onDestroy(unmount);
</script>

<div class="plugin-section" bind:this={host}></div>

<style>
  .plugin-section { padding-bottom: 4px; }
</style>
