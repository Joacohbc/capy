<script>
  // Mounts a plugin's sidebar section while visible; unmounting stops its timers (no work while hidden).
  import { onDestroy, untrack } from "svelte";
  import { createApi } from "@/plugins/host.js";

  let { section, visible = true, mode = "full", hooks, header } = $props();

  let host = $state();
  let mounted = null;
  let currentMode = untrack(() => mode);
  const modeListeners = new Set();
  const sectionApi = {
    setBadge: (text) => header.setBadge(text),
    setActions: (actions) => header.setActions(actions),
    get mode() { return currentMode; },
    onMode(fn) { modeListeners.add(fn); return () => modeListeners.delete(fn); },
  };

  function mount() {
    const { api, dispose } = createApi(section.plugin, hooks, sectionApi);
    let cleanup = null;
    try {
      cleanup = section.module.mount?.(section.id, host, api) ?? null;
    } catch (e) {
      hooks.notice(`plugin ${section.plugin.id}: ${e?.message ?? e}`);
    }
    mounted = () => {
      try { if (typeof cleanup === "function") cleanup(); } catch {}
      dispose();
      modeListeners.clear();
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

  $effect(() => {
    const next = mode;
    if (next === currentMode) return;
    currentMode = next;
    untrack(() => { for (const fn of modeListeners) try { fn(next); } catch (e) { console.warn(e); } });
  });

  onDestroy(unmount);
</script>

<div class="plugin-section {mode}" bind:this={host}></div>

<style>
  .plugin-section.full { padding-bottom: 4px; }
</style>
