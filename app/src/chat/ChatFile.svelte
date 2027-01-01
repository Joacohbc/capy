<script>
  // A file that a message points at. Only its path was sent: it is read when the user asks for it.
  import { onDestroy, onMount } from "svelte";
  import { iconUrl, loadIcons } from "@/icons/icons.js";
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { extensionOf, MIME, viewerFor } from "@/viewers/kinds.js";

  let { path, themeTick = 0, tokenColors = null, zoom = 1, onOpenPath = () => {}, onNotice = () => {} } = $props();

  const MAX_LINES = 200;

  let isOpen = $state(false);
  let icon = $state(null);
  let image = $state(null);
  let text = $state(null);
  let isCut = $state(false);
  let error = $state("");
  let isGone = false;
  const name = $derived(path.split("/").pop());
  const kind = $derived(viewerFor(path) ?? "text");
  /** Those with a viewer of their own that does not fit in a message. */
  const isPanelOnly = $derived(kind === "pdf" || kind === "note");

  onMount(() => loadIcons().then(() => (icon = iconUrl(name))));
  onDestroy(() => {
    isGone = true;
    if (image) URL.revokeObjectURL(image);
  });

  async function toggle() {
    if (isPanelOnly) return onOpenPath(path);
    isOpen = !isOpen;
    if (!isOpen || kind === "markdown") return;
    error = "";
    try {
      if (kind === "image") {
        const bytes = await invoke("file_bytes", { path, host: null });
        if (isGone) return;
        if (image) URL.revokeObjectURL(image);
        image = URL.createObjectURL(new Blob([bytes], { type: MIME[extensionOf(path)] ?? "application/octet-stream" }));
        return;
      }
      const lines = (await invoke("file_read", { path, host: null })).text.split("\n");
      isCut = lines.length > MAX_LINES;
      text = lines.slice(0, MAX_LINES).join("\n");
    } catch (e) {
      error = typeof e === "string" ? e : (e?.message ?? t("No se pudo leer el archivo"));
    }
  }
</script>

<div class="file">
  <div class="chip">
    <button class="name" title={path} aria-expanded={isPanelOnly ? undefined : isOpen} onclick={toggle}>
      {#if icon}<img src={icon} alt="" width="14" height="14" />{:else}<Icon name="files" size={14} />{/if}
      <span>{name}</span>
      {#if !isPanelOnly}<Icon name={isOpen ? "chevronUp" : "eye"} size={12} />{/if}
    </button>
    <button class="open" title={t("Abrir en un panel")} aria-label={t("Abrir en un panel")} onclick={() => onOpenPath(path)}><Icon name="external" size={12} /></button>
  </div>
  {#if isOpen}
    <div class="preview" class:document={kind === "markdown"}>
      {#if error}<p>{error}</p>
      {:else if kind === "markdown"}
        {#await import("@/viewers/MarkdownViewer.svelte") then { default: MarkdownViewer }}
          <MarkdownViewer isBare {path} relativePath="" {themeTick} {tokenColors} {zoom} {onOpenPath} {onNotice} />
        {/await}
      {:else if image}<img src={image} alt={name} />
      {:else if text !== null}<pre>{text}</pre>{#if isCut}<p>{t("Solo se ven las primeras {n} líneas", { n: MAX_LINES })}</p>{/if}{/if}
    </div>
  {/if}
</div>

<style>
  .file { max-width: 100%; }
  .chip { display: inline-flex; max-width: 100%; border: 1px solid var(--line); border-radius: 6px; background: var(--bg-card); overflow: hidden; }
  button { display: flex; align-items: center; gap: 6px; min-width: 0; padding: 4px 8px; border: 0; background: none; color: var(--fg); font: inherit; cursor: pointer; }
  button:hover { background: var(--bg-hover); }
  .name span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .open { flex-shrink: 0; border-left: 1px solid var(--line); color: var(--fg-muted); }
  .preview { position: relative; max-height: 420px; margin-top: 6px; border: 1px solid var(--line); border-radius: 6px; background: var(--bg-card); overflow: auto; }
  .preview.document { height: 420px; overflow: hidden; resize: vertical; max-height: none; }
  .preview img { display: block; max-width: 100%; margin: 0 auto; }
  pre { margin: 0; padding: 8px 10px; font-family: var(--font-mono); font-size: 0.92em; user-select: text; }
  p { margin: 0; padding: 8px 10px; color: var(--fg-muted); }
</style>
