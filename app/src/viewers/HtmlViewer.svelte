<script>
  // HTML preview (D46): see `viewers/html.js` for what the sandbox and the CSP allow.
  import { onDestroy, onMount } from "svelte";
  import { invoke, listen } from "@/lib/ipc.js";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { MAX_HTML_PREVIEW_BYTES, previewDocument } from "@/viewers/html.js";
  import { t } from "@/lib/i18n.js";

  let { path, remoteHost = null, relativePath, controls = null, onFocusRequest } = $props();

  let doc = $state(null);
  let error = $state("");
  let stopWatch;

  async function load() {
    try {
      const file = await invoke("file_read", { path, host: remoteHost });
      if (file.size > MAX_HTML_PREVIEW_BYTES) {
        doc = null;
        error = t("El archivo es demasiado grande para la vista previa.");
        return;
      }
      doc = previewDocument(file.text);
      error = "";
    } catch (e) {
      error = String(e?.message ?? e?.kind ?? e);
    }
  }

  onMount(async () => {
    load();
    stopWatch = await listen("file-changed", (e) => { if (e.payload === path) load(); });
  });
  onDestroy(() => stopWatch?.());
</script>

<ViewerShell {path} {relativePath} {onFocusRequest} {controls} info={t("Vista previa sin scripts ni red")}>
  {#if error}
    <p class="error">{error}</p>
  {:else if doc !== null}
    <!-- `sandbox=""` on purpose: scripts, same origin, popups and forms all stay off (D46). -->
    <iframe title={t("Vista previa de HTML")} sandbox="" referrerpolicy="no-referrer" srcdoc={doc}></iframe>
  {/if}
</ViewerShell>

<style>
  /* The page draws on its own canvas: a light system background, as a browser would give it. */
  iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; color-scheme: light; background: Canvas; }
  .error { color: var(--danger); padding: 12px; }
</style>
