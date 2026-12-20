<script>
  // HTML preview (D46): see `viewers/html.js` for what the sandbox and the CSP allow.
  import { invoke } from "@/lib/ipc.js";
  import ViewerShell from "@/viewers/ViewerShell.svelte";
  import { MAX_HTML_PREVIEW_BYTES, previewDocument } from "@/viewers/html.js";
  import { t } from "@/lib/i18n.js";

  let { path, remoteHost = null, focused = false, relativePath, controls = null, onFocusRequest } = $props();

  let doc = $state(null);
  let error = $state("");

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
      return true;
    } catch (e) {
      // A failed reload keeps what was shown; the shell's banner says it is outdated.
      if (doc !== null) return false;
      error = String(e?.message ?? e?.kind ?? e);
      return false;
    }
  }
</script>

<ViewerShell {path} {relativePath} {remoteHost} {focused} onLoad={load} {onFocusRequest} {controls} info={t("Vista previa sin scripts ni red")}>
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
