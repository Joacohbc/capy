<script>
  // The live part of a board in a browser. It runs only after a click, also when the page loads
  // again: one that hangs the page cannot do it twice.
  import { createInbox, createTouchWatch, framedDocument } from "@/boards/frame.js";
  import { t } from "@/lib/i18n.js";

  let { title, read, zoom = 1, onOpen = () => {}, onFocusRequest = () => {} } = $props();

  let frame = $state(null);
  let content = $state.raw(null);
  let isLoading = $state(false);
  let why = $state("");
  let error = $state("");
  let receive = null;
  const touch = createTouchWatch();

  async function run() {
    if (isLoading) return;
    isLoading = true;
    why = error = "";
    receive = createInbox({
      onOpen,
      isTouched: () => touch.isTouched(frame),
      onError: (text) => (error ||= text),
      onFlood: () => {
        content = null;
        why = t("El tablero envió demasiados datos y se detuvo");
      },
    });
    try {
      content = await framedDocument(await read(), { title });
    } catch (e) {
      why = String(e?.message ?? e);
    }
    isLoading = false;
  }

  const hear = (event) => frame && event.source === frame.contentWindow && receive(event.data);
  // A click inside of a frame is only known because it takes the keyboard from the page.
  const onBlur = () => frame && document.activeElement === frame && onFocusRequest();
</script>

<svelte:window onmessage={hear} onblur={onBlur} onpointerdowncapture={touch.elsewhere} onpointerupcapture={touch.elsewhere} onkeydowncapture={touch.elsewhere} />

{#if content}
  <iframe bind:this={frame} {title} sandbox="allow-scripts" onpointerenter={touch.enter} referrerpolicy="no-referrer" srcdoc={content} style:zoom></iframe>
  {#if error}<p class="error" role="status">{t("El tablero tiene un error: {error}", { error })}</p>{/if}
{:else}
  <div class="start">
    {#if why}<p role="alert">{why}</p>{/if}
    <button disabled={isLoading} onclick={run}>{why ? t("Cargar de nuevo") : t("Ver la parte interactiva")}</button>
  </div>
{/if}

<style>
  iframe { flex: 1 1 0; width: 100%; min-height: 0; border: 0; background: var(--bg-card); }
  .error { flex-shrink: 0; margin: 0; padding: 6px 12px; border-top: 1px solid var(--line); font-size: 12px; color: var(--danger); overflow-wrap: anywhere; max-height: 25%; overflow-y: auto; }
  .start { flex: 1 1 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; padding: 12px; text-align: center; font-size: 12px; color: var(--fg-muted); }
  .start p { margin: 0; overflow-wrap: anywhere; }
  button { min-height: 28px; padding: 0 12px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-selected); color: var(--fg); font: inherit; cursor: pointer; transition: background var(--ease), border-color var(--ease); }
  button:hover:not(:disabled) { background: var(--bg-hover); border-color: var(--line-focus); }
  button:focus-visible { outline: 1px solid var(--accent); outline-offset: 2px; }
  button:disabled { opacity: 0.4; cursor: default; }
  @media (pointer: coarse) { button { min-height: 40px; } }
</style>
