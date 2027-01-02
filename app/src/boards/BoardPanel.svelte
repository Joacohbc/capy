<script>
  // What an agent shows with `board`: Markdown with capy's viewer and, below, a live part that runs
  // in a native view with its own process, placed over the gap this measures.
  import { onMount, untrack } from "svelte";
  import BoardFrame from "@/boards/BoardFrame.svelte";
  import MarkdownViewer from "@/viewers/MarkdownViewer.svelte";
  import { invoke } from "@/lib/ipc.js";
  import { hasFeature } from "@/lib/platform.js";
  import { t } from "@/lib/i18n.js";
  import { boards, forgetClick, isClicked, noticeOf, watchBoards } from "@/boards/boards.js";
  import { boardKey } from "@/boards/history.js";
  import { boardDocument, fontFaces, fontFamilies, themeCss } from "@/boards/document.js";
  import { followGap } from "@/boards/place.js";

  let {
    panelId,
    state: board,
    /** The panel is in a Space of this machine; the layout of another may say anything. */
    isLocal = true,
    focused = false, focusTick = 0, themeTick = 0, tokenColors = null, zoom = 1, onNotice = () => {}, onFocusRequest = () => {}, onOpenPath = () => {}, onOpenFile = () => {}, onTitles = () => {} } = $props();

  // Derived: `focused` is read again with every change of the tab, and would take the focus each time.
  const isFocused = $derived(focused);
  const key = $derived(boardKey(board));
  const isHere = $derived(isLocal && hasFeature("agentPanels"));
  // A browser has no native views: there it is a frame of the page.
  const isNative = hasFeature("window");
  let gap = $state(null);
  let root = $state(null);
  let markdown = $state.raw(null);
  let status = $state("off");
  let why = $state("");
  let isTextGone = $state(false);
  let isHtmlGone = $state(false);
  let rect = null;
  const notice = $derived(isHtmlGone ? { text: t("El contenido de este tablero ya no está") } : noticeOf(status, why));

  const read = async (path) => (await invoke("file_read", { path, host: null })).text;

  /** One of the titles of `onTitles`, by its place. */
  export const goToTitle = (index) => markdown?.goToTitle(index);

  const readHtml = () =>
    read(board.html).catch((e) => {
      isHtmlGone = e?.kind === "not_found";
      throw e?.message ?? t("No se pudo leer el tablero");
    });

  async function load() {
    const html = await readHtml();
    return { document: boardDocument(html, { theme: themeCss(), title: board.title }), fonts: fontFaces(html), families: String(fontFamilies()) };
  }
  const show = (options) => boards.show(panelId, key, load, options);

  onMount(() => {
    if (!isHere) return;
    if (isNative) boards.take(panelId, key);
    if (board.text) read(board.text).catch(() => (isTextGone = true));
    if (!board.html || !isNative) return;
    const update = () => ([status, why] = [boards.statusOf(panelId, key), boards.whyOf(panelId)]);
    const unwatch = watchBoards(update);
    let hasLeft = false;
    update();
    read(board.html).then(() => !hasLeft && show(), () => (isHtmlGone = true));
    return () => {
      hasLeft = true;
      unwatch();
      boards.leave(panelId);
    };
  });

  $effect(() => {
    if (!gap || !isNative) return;
    const stop = followGap(gap, (next) => boards.place(panelId, (rect = next), untrack(() => zoom)));
    return stop;
  });
  $effect(() => isNative && boards.place(panelId, rect, zoom));

  // The keyboard goes from the native view to this panel, never to a terminal. After a click in the
  // view it stays there: taking it would undo the click.
  const takeKeyboard = () => {
    if (isFocused && root && !isClicked(panelId) && !root.contains(document.activeElement)) untrack(() => root.focus({ preventScroll: true }));
  };
  $effect(() => {
    void focusTick;
    if (!isFocused) forgetClick(panelId);
    else takeKeyboard();
  });
  // When the view gives it back, unless something of capy already has it.
  $effect(() => watchBoards(() => document.activeElement === document.body && takeKeyboard()));
</script>

{#if !isHere}
  <p class="elsewhere">{t("Ábrelo en capy de escritorio")}</p>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="board" bind:this={root} tabindex="-1" role="group" aria-label={board.title} onmousedown={onFocusRequest}>
    {#if board.text && !(isTextGone && isHtmlGone)}
      <div class="text">
        {#if isTextGone}<p class="note">{t("El contenido de este tablero ya no está")}</p>
        {:else}{#key board.updated}<MarkdownViewer bind:this={markdown} isBare {onTitles} path={board.text} relativePath="" {focused} {themeTick} {tokenColors} {zoom} {onOpenPath} {onNotice} />{/key}{/if}
      </div>
    {/if}
    {#if board.html && !isNative && !isHtmlGone}
      <div class="live">
        {#key key}<BoardFrame title={board.title} read={readHtml} {zoom} onOpen={(file) => onOpenFile(file)} {onFocusRequest} />{/key}
      </div>
    {:else if board.html}
      <div class="gap" bind:this={gap}>
        {#if notice}
          <p role="status">{notice.text}</p>
          {#if notice.action}<button onclick={() => show({ click: true })}>{notice.action}</button>{/if}
        {:else if status === "stuck"}
          <p role="alert">{t("El tablero no responde")}</p>
          <div class="actions">
            <button onclick={() => boards.wait(panelId)}>{t("Esperar")}</button>
            <button class="danger" onclick={() => boards.stop(panelId)}>{t("Detener")}</button>
          </div>
        {:else}
          <p>{board.title}</p>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .elsewhere { display: grid; place-items: center; height: 100%; margin: 0; padding: 16px; text-align: center; font-size: 12px; color: var(--fg-muted); }
  .board { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg-card); outline: none; }
  .text { position: relative; flex: 1 1 0; min-height: 0; display: flex; flex-direction: column; }
  .live { flex: 1 1 0; min-height: 0; display: flex; flex-direction: column; }
  .text:has(+ :is(.gap, .live)) { flex: 0 1 auto; max-height: 50%; border-bottom: 1px solid var(--line); }
  .text:has(+ :is(.gap, .live)) :global(.md) { --md-col: calc(100cqw - 24px); max-width: none; padding: 12px; }
  .text:has(+ :is(.gap, .live)) :global(.md > :last-child) { margin-bottom: 0; }
  .note { margin: 12px; font-size: 12px; color: var(--fg-muted); }
  /* The native view is a rectangle: it ends before the round corners of the card, and the grip of a floating panel. */
  .gap { margin-bottom: var(--radius-card); flex: 1 1 0; min-height: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; padding: 12px; text-align: center; font-size: 12px; color: var(--fg-muted); overflow: hidden; }
  :global(.slot.floating) .gap { margin-bottom: 14px; }
  .gap p { margin: 0; overflow-wrap: anywhere; }
  .actions { display: flex; gap: 6px; }
  button { height: 28px; padding: 0 12px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-selected); color: var(--fg); font: inherit; cursor: pointer; transition: background var(--ease), border-color var(--ease); }
  button:hover { background: var(--bg-hover); }
  button:hover:not(.danger) { border-color: var(--line-focus); }
  button:focus-visible { outline: 1px solid var(--accent); outline-offset: 2px; }
  .danger { border-color: var(--danger); }
</style>
