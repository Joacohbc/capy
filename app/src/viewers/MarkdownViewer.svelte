<script>
  import { onDestroy, onMount, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { renderMarkdown, resolveRelative } from "@/viewers/markdown.js";
  import { extensionOf, MIME } from "@/viewers/kinds.js";
  import { t } from "@/lib/i18n.js";

  const MAX_IMAGES = 50;

  let { path, remoteHost = null, relativePath, controls = null, onOpenText, onOpenPath, onNotice, onFocusRequest } = $props();

  let html = $state("");
  let error = $state("");
  let article;
  let blobs = [];
  let stopWatch;

  function releaseImages() {
    for (const url of blobs) URL.revokeObjectURL(url);
    blobs = [];
  }

  /** Local images become blob URLs (the webview cannot read files); remote ones load directly. */
  async function loadImages() {
    releaseImages();
    const images = [...article.querySelectorAll("img[data-src]")].slice(0, MAX_IMAGES);
    for (const img of images) {
      const src = img.dataset.src;
      if (/^https:/i.test(src)) { img.src = src; continue; }
      const local = resolveRelative(path, src);
      if (!local) continue;
      invoke("file_bytes", { path: local, host: remoteHost }).then((buffer) => {
        const url = URL.createObjectURL(new Blob([buffer], { type: MIME[extensionOf(local)] ?? "image/png" }));
        blobs.push(url);
        img.src = url;
      }).catch(() => {});
    }
  }

  async function load() {
    try {
      const file = await invoke("file_read", { path, host: remoteHost });
      html = renderMarkdown(file.text);
      error = "";
      await tick();
      loadImages();
    } catch (e) {
      error = String(e?.message ?? e?.kind ?? e);
    }
  }

  function onClick(e) {
    const link = e.target.closest("a[href]");
    if (!link) return;
    e.preventDefault();
    const href = link.getAttribute("href");
    if (href.startsWith("#")) {
      const id = decodeURIComponent(href.slice(1)).toLowerCase();
      [...article.querySelectorAll("h1,h2,h3,h4,h5,h6")].find((h) => h.textContent.trim().toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-") === id)?.scrollIntoView();
      return;
    }
    if (/^https?:/i.test(href)) {
      invoke("open_url", { url: href.replace(/^http:/i, "https:") }).catch((err) => onNotice(String(err)));
      return;
    }
    const local = resolveRelative(path, href);
    if (local) onOpenPath(local);
  }

  onMount(async () => {
    load();
    stopWatch = await listen("file-changed", (e) => { if (e.payload === path) load(); });
  });

  onDestroy(() => {
    stopWatch?.();
    releaseImages();
  });
</script>

<ViewerShell {path} {relativePath} {onFocusRequest} {controls} info={t("vista previa")}>
  {#snippet actions()}
  {/snippet}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="scroll" onclick={onClick}>
    {#if error}<p class="error">{error}</p>{/if}
    <article class="md" bind:this={article}>{@html html}</article>
  </div>
</ViewerShell>

<style>
  .scroll { position: absolute; inset: 0; overflow: auto; }
  .md { max-width: 860px; margin: 0 auto; padding: 16px 32px 48px; line-height: 1.6; font-size: 14px; }
  .md :global(h1), .md :global(h2) { border-bottom: 1px solid var(--border); padding-bottom: 0.3em; }
  .md :global(h1) { font-size: 1.9em; }
  .md :global(h2) { font-size: 1.45em; margin-top: 1.4em; }
  .md :global(a) { color: var(--accent-text, var(--accent)); text-decoration: none; }
  .md :global(a:hover) { text-decoration: underline; }
  .md :global(code) { font-family: var(--font-mono); font-size: 0.9em; padding: 0.1em 0.35em; border-radius: var(--radius-ctl); background: color-mix(in srgb, var(--fg) 9%, transparent); }
  .md :global(pre) { padding: 12px; border-radius: var(--radius-card); background: color-mix(in srgb, var(--fg) 6%, var(--bg)); overflow: auto; }
  .md :global(pre code) { padding: 0; background: none; }
  .md :global(blockquote) { margin: 0; padding: 0 1em; border-left: 3px solid var(--border); color: var(--fg-muted); }
  .md :global(table) { border-collapse: collapse; }
  .md :global(th), .md :global(td) { border: 1px solid var(--border); padding: 4px 10px; }
  .md :global(img) { max-width: 100%; }
  .md :global(hr) { border: 0; border-top: 1px solid var(--border); }
  .error { color: var(--danger); padding: 12px; }
</style>
