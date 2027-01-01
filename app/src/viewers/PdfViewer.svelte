<script>
  import { hasFeature } from "@/lib/platform.js";
  import { onDestroy, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { normalizeScrollView, PDF_ZOOM_MAX, PDF_ZOOM_MIN, restoreScrollTop, viewToSave } from "@/viewers/scrollAnchor.js";

  let { path, remoteHost = null, focused = false, relativePath, controls = null, onOpenExternal, onFocusRequest, viewState = null, onViewState = () => {} } = $props();

  // Saved page, zoom and scroll (panel `state.view`): the panel remounts on every tab switch.
  const savedView = normalizeScrollView(untrack(() => viewState));
  let restored = false;
  let scrollTop = 0;

  let canvas;
  let stage;
  let doc = null;
  let task = null;
  let page = $state(savedView.page ?? 1);
  let pages = $state(0);
  let zoom = $state(savedView.zoom ?? 0);
  let error = $state("");
  let destroyed = false;

  async function pdfjs() {
    const lib = await import("pdfjs-dist/legacy/build/pdf.mjs");
    const worker = await import("pdfjs-dist/legacy/build/pdf.worker.min.mjs?url");
    lib.GlobalWorkerOptions.workerSrc = worker.default;
    return lib;
  }

  async function load() {
    try {
      const lib = await pdfjs();
      const data = new Uint8Array(await invoke("file_bytes", { path, host: remoteHost }));
      const next = await lib.getDocument({ data, isEvalSupported: false }).promise;
      // Unmounted while parsing: nothing will ever destroy this document but us.
      if (destroyed) {
        await next.destroy();
        return false;
      }
      const old = doc;
      doc = next;
      await old?.destroy();
      pages = doc.numPages;
      page = Math.min(page, pages);
      error = "";
      await render();
      // Only after the first load: a reload after an external change keeps the current scroll.
      if (!restored) {
        restored = true;
        scrollTop = restoreScrollTop(stage, savedView.top);
      }
      return true;
    } catch (e) {
      // A failed reload keeps what was shown; the shell's banner says it is outdated.
      if (doc) return false;
      error = t("No se pudo abrir el PDF: {error}", { error: e?.message ?? e });
      return false;
    }
  }

  /** Only the current page is rasterized, so memory stays at one canvas whatever the PDF size. */
  async function render() {
    if (!doc || !canvas) return;
    task?.cancel();
    const p = await doc.getPage(page);
    const base = p.getViewport({ scale: 1 });
    const scale = zoom || Math.max(0.2, (stage.clientWidth - 32) / base.width);
    const ratio = window.devicePixelRatio || 1;
    const viewport = p.getViewport({ scale: scale * ratio });
    canvas.width = viewport.width;
    canvas.height = viewport.height;
    canvas.style.width = `${viewport.width / ratio}px`;
    canvas.style.height = `${viewport.height / ratio}px`;
    task = p.render({ canvasContext: canvas.getContext("2d"), viewport });
    try {
      await task.promise;
    } catch {
      // Cancelled by a newer render.
    } finally {
      p.cleanup();
    }
  }

  function go(delta) {
    const next = Math.min(pages, Math.max(1, page + delta));
    if (next === page) return;
    page = next;
    stage.scrollTop = 0;
    render();
  }

  function setZoom(value) {
    zoom = value;
    render();
  }

  function onKey(e) {
    if (e.key === "PageDown" || e.key === "ArrowRight") { e.preventDefault(); go(1); }
    if (e.key === "PageUp" || e.key === "ArrowLeft") { e.preventDefault(); go(-1); }
  }

  onDestroy(() => {
    destroyed = true;
    const view = viewToSave({ ...(page > 1 ? { page } : {}), ...(zoom ? { zoom } : {}), top: Math.round(scrollTop) }, savedView, restored);
    if (view) onViewState(view);
    task?.cancel();
    doc?.destroy();
    doc = null;
  });
</script>

<ViewerShell {path} {relativePath} {remoteHost} {focused} onLoad={load} {onFocusRequest} {controls} info={pages ? t("página {page} de {pages}", { page, pages }) : ""}>
  {#snippet actions()}
    <button disabled={page <= 1} title={t("Página anterior")} aria-label={t("Página anterior")} onclick={() => go(-1)}><Icon name="chevronLeft" size={14} /></button>
    <button disabled={page >= pages} title={t("Página siguiente")} aria-label={t("Página siguiente")} onclick={() => go(1)}><Icon name="chevronRight" size={14} /></button>
    <button class:on={!zoom} onclick={() => setZoom(0)}>{t("Ancho")}</button>
    <button title={t("Alejar")} aria-label={t("Alejar")} onclick={() => setZoom(Math.max(PDF_ZOOM_MIN, (zoom || 1) / 1.25))}><Icon name="zoomOut" size={14} /></button>
    <button title={t("Acercar")} aria-label={t("Acercar")} onclick={() => setZoom(Math.min(PDF_ZOOM_MAX, (zoom || 1) * 1.25))}><Icon name="zoomIn" size={14} /></button>
    {#if hasFeature("desktopApps")}<button onclick={() => onOpenExternal(path)}>{t("Abrir con…")}</button>{/if}
  {/snippet}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="stage" bind:this={stage} role="document" aria-label="PDF" tabindex="0" onkeydown={onKey} onscroll={() => (scrollTop = stage.scrollTop)}>
    {#if error}<p class="error">{error}</p>{/if}
    <canvas bind:this={canvas}></canvas>
  </div>
</ViewerShell>

<style>
  .stage { position: absolute; inset: 0; overflow: auto; padding: 16px; text-align: center; background: color-mix(in srgb, var(--fg) 6%, var(--bg)); outline: none; }
  canvas { box-shadow: 0 2px 10px rgba(0, 0, 0, 0.35); background: #fff; }
  .error { color: var(--danger); }
</style>
