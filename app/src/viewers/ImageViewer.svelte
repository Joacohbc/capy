<script>
  import { hasFeature } from "@/lib/platform.js";
  import { onDestroy, onMount } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import { listen } from "@/lib/ipc.js";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { extensionOf, MIME } from "@/viewers/kinds.js";
  import { t } from "@/lib/i18n.js";

  let { path, remoteHost = null, relativePath, controls = null, onOpenText, onOpenExternal, onFocusRequest } = $props();

  let url = $state(null);
  let error = $state("");
  let size = $state(null);
  let bytes = $state(0);
  let fit = $state(true);
  let zoom = $state(1);
  let stopWatch;

  async function load() {
    try {
      const buffer = await invoke("file_bytes", { path, host: remoteHost });
      bytes = buffer.byteLength;
      const next = URL.createObjectURL(new Blob([buffer], { type: MIME[extensionOf(path)] ?? "application/octet-stream" }));
      if (url) URL.revokeObjectURL(url);
      url = next;
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  function onWheel(e) {
    if (!e.ctrlKey) return;
    e.preventDefault();
    fit = false;
    zoom = Math.min(16, Math.max(0.05, zoom * (e.deltaY < 0 ? 1.15 : 1 / 1.15)));
  }

  onMount(async () => {
    load();
    stopWatch = await listen("file-changed", (e) => { if (e.payload === path) load(); });
  });

  onDestroy(() => {
    stopWatch?.();
    if (url) URL.revokeObjectURL(url);
  });
</script>

<ViewerShell {path} {relativePath} {onFocusRequest} {controls} info={size ? `${size.w} × ${size.h} px · ${(bytes / 1024).toFixed(0)} KB${fit ? "" : ` · ${Math.round(zoom * 100)}%`}` : ""}>
  {#snippet actions()}
    <button class:on={fit} onclick={() => (fit = true)}>{t("Ajustar")}</button>
    <button class:on={!fit && zoom === 1} onclick={() => { fit = false; zoom = 1; }}>100%</button>
    {#if hasFeature("desktopApps")}<button onclick={() => onOpenExternal(path)}>{t("Abrir con…")}</button>{/if}
  {/snippet}
  <div class="stage" class:fit onwheel={onWheel}>
    {#if error}
      <p class="error">{error}</p>
    {:else if url}
      <img src={url} alt={relativePath} style={fit ? "" : `width:${(size?.w ?? 0) * zoom}px`} onload={(e) => (size = { w: e.currentTarget.naturalWidth, h: e.currentTarget.naturalHeight })} />
    {/if}
  </div>
</ViewerShell>

<style>
  .stage { position: absolute; inset: 0; overflow: auto; display: flex; padding: 16px; box-sizing: border-box; background-color: var(--bg); background-image: linear-gradient(45deg, color-mix(in srgb, var(--fg) 6%, transparent) 25%, transparent 25%, transparent 75%, color-mix(in srgb, var(--fg) 6%, transparent) 75%), linear-gradient(45deg, color-mix(in srgb, var(--fg) 6%, transparent) 25%, transparent 25%, transparent 75%, color-mix(in srgb, var(--fg) 6%, transparent) 75%); background-size: 16px 16px; background-position: 0 0, 8px 8px; }
  .stage.fit img { max-width: 100%; max-height: 100%; }
  .stage.fit { overflow: hidden; }
  img { margin: auto; flex-shrink: 0; image-rendering: auto; min-width: 16px; }
  .stage.fit img { flex-shrink: 1; min-height: 0; object-fit: contain; }
  .error { color: var(--danger); }
</style>
