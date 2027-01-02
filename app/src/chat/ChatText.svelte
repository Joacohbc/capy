<script>
  // The Markdown of a message, with its diagrams. Another agent wrote it: nothing is loaded from
  // the network, and it only becomes HTML through the sanitizer.
  import { onDestroy, tick } from "svelte";
  import { openLink } from "@/lib/links.js";
  import { secureLink } from "@/lib/webUrl.js";
  import { t } from "@/lib/i18n.js";
  import { hasSelection, MAX_MERMAID_CHARS, renderMarkdown } from "@/viewers/markdown.js";
  import { linkOf, showDrawing } from "@/viewers/drawing.js";
  import { drawDiagram } from "@/chat/diagrams.js";

  let {
    text,
    themeTick = 0,
    /** `(address)`: the picture that it names, as a promise of a Blob, or of null to leave a link. */
    pictureOf = null,
    /** An address inside of the document itself, like `assets/a.mp4`. */
    onAsset = null,
    onOpenPath = () => {}, onNotice = () => {},
  } = $props();

  let root = $state(null);
  let run = 0;
  const html = $derived(renderMarkdown(text));

  $effect(() => {
    void html;
    void themeTick;
    if (root) enhance();
  });
  /** The pictures that are shown, which the browser keeps until they are given back. */
  let pictures = [];
  /** Gives back those that no image of `root` shows now. */
  function dropPictures(root = null) {
    const used = new Set([...(root?.querySelectorAll("img") ?? [])].map((image) => image.src));
    pictures = pictures.filter((url) => used.has(url) || URL.revokeObjectURL(url));
  }
  onDestroy(() => {
    run++;
    dropPictures();
  });

  async function enhance() {
    const mine = ++run;
    await tick();
    // The headings of one message could take the id of something else in the window.
    for (const element of root?.querySelectorAll("[id]") ?? []) element.removeAttribute("id");
    dropPictures(root);
    for (const image of root?.querySelectorAll("img") ?? []) {
      if (pictures.includes(image.src)) continue;
      const address = image.dataset.src ?? "";
      const picture = await pictureOf?.(address)?.catch((e) => void console.error("picture", e));
      if (mine !== run) return;
      if (picture) {
        image.src = URL.createObjectURL(picture);
        pictures.push(image.src);
        continue;
      }
      const link = Object.assign(document.createElement("a"), { textContent: image.alt || address });
      link.setAttribute("href", address);
      image.replaceWith(image.closest("a") ? link.textContent : link);
    }
    for (const block of root?.querySelectorAll(".mermaid-block") ?? []) {
      const source = (block.dataset.source ??= block.textContent.trim());
      if (source.length > MAX_MERMAID_CHARS) continue;
      const svg = await drawDiagram(source).catch(() => null);
      if (mine !== run) return;
      if (svg) show(block, svg);
      else if (!block.querySelector(".failed")) block.append(Object.assign(document.createElement("p"), { className: "failed", textContent: t("No se pudo renderizar el diagrama Mermaid") }));
    }
  }

  function show(block, svg) {
    const box = Object.assign(document.createElement("div"), { className: "drawing", title: t("Clic para verlo en su tamaño o ajustado") });
    const drawn = showDrawing(box, svg);
    if (!drawn) return;
    const width = drawn.viewBox.baseVal?.width || 600;
    let isWhole = true;
    const fit = () => {
      drawn.style.width = isWhole ? `min(100%, ${width}px)` : `${width}px`;
      drawn.style.height = "auto";
    };
    box.addEventListener("click", (e) => {
      if (linkOf(e) || hasSelection(window.getSelection())) return;
      isWhole = !isWhole;
      fit();
    });
    fit();
    block.replaceChildren(box);
  }

  function onClick(e) {
    const link = linkOf(e);
    if (!link) return;
    // The page of capy itself never goes anywhere.
    e.preventDefault();
    const address = link.getAttribute("href") ?? "";
    if (/^https?:/i.test(address)) return void openLink(secureLink(address)).catch((error) => onNotice(String(error?.message ?? error)));
    const path = safeDecode(address.split("#")[0]);
    if (path.startsWith("/")) onOpenPath(path);
    else if (onAsset && path.startsWith("assets/")) onAsset(path);
    else if (path) onNotice(t("Ese enlace no tiene la ruta completa del archivo"));
  }

  function safeDecode(address) {
    try {
      return decodeURIComponent(address);
    } catch {
      return address;
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="text" bind:this={root} onclick={onClick} onauxclick={onClick}>{@html html}</div>

<style>
  .text { min-width: 0; line-height: 1.5; overflow-wrap: anywhere; user-select: text; }
  .text :global(:is(p, ul, ol, pre, table, blockquote, .mermaid-block, .code-block)) { margin: 0 0 6px; }
  .text > :global(:last-child) { margin-bottom: 0; }
  .text :global(:is(h1, h2, h3, h4, h5, h6)) { margin: 8px 0 4px; font-size: 1.08em; font-weight: 600; }
  .text :global(:is(ul, ol)) { padding-left: 20px; }
  .text :global(img) { max-width: 100%; height: auto; border-radius: 6px; }
  .text :global(a) { color: var(--accent); cursor: pointer; }
  .text :global(code) { font-family: var(--font-mono); font-size: 0.92em; }
  .text :global(:not(pre) > code) { padding: 1px 4px; border-radius: 4px; background: var(--bg-hover); }
  .text :global(pre) { padding: 8px 10px; border: 1px solid var(--line); border-radius: 6px; background: var(--bg-card); overflow-x: auto; overflow-wrap: normal; }
  .text :global(blockquote) { padding-left: 10px; border-left: 2px solid var(--line); color: var(--fg-muted); }
  .text :global(table) { display: block; max-width: 100%; overflow-x: auto; border-collapse: collapse; }
  .text :global(:is(td, th)) { padding: 3px 8px; border: 1px solid var(--line); text-align: left; }
  .text :global(.drawing) { max-height: 420px; padding: 8px; border: 1px solid var(--line); border-radius: 6px; background: var(--bg-card); overflow: auto; cursor: zoom-in; }
  .text :global(.failed) { color: var(--fg-muted); font-size: 0.9em; }
</style>
