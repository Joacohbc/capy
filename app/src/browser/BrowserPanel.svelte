<script module>
  /** Panels the user already chose to open in this load of the page. */
  const openedHere = new Set();
  /** Panels shown with a clean session only here, because their profile is in use. */
  const cleanHere = new Set();
</script>

<script>
  // A page of a headless Chromium browser drawn on a canvas (D61). The browser belongs to Rust: this
  // shows its pictures and sends the mouse and the keyboard. Unmounting only hides the page.
  import { onMount, untrack } from "svelte";
  import { Channel, invoke, listen } from "@/lib/ipc.js";
  import { hasFeature } from "@/lib/platform.js";
  import { readText, writeText } from "@/lib/clipboard.js";
  import { openDialog } from "@/lib/window.js";
  import PanelFrame from "@/layout/PanelFrame.svelte";
  import { panelIcon } from "@/layout/panelIcon.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { PAD } from "@/terminal/ime.js";
  import { TouchScroll } from "@/terminal/touch.js";
  import { clipboardAction, isComposing, keyInput, mouseInput, textInput, wheelInput } from "@/browser/input.js";
  import { atMostEvery, CLEAN, isAgentProfile, panelTitle, panelUrl, profileFrom, profileOptions } from "@/browser/webPanels.js";

  /** `MAX_SHOWN_CHARS` of `capy_core::browser::tab`. */
  const MAX_SHOWN = 2048;

  let { panelId, state: saved, focused = false, focusTick = 0, zoom = 1, onZoom, onFocusRequest = () => {}, onState = () => {}, onPopup = () => {}, onChangeBrowser = () => {}, onOpenWindow = () => {}, onNotice = () => {}, controls } = $props();

  // Derived: `focused` is read again with every change of the tab, and would take the focus each time.
  const isFocused = $derived(focused);

  const RESIZE_DELAY_MS = 80;
  /** A page can change its address many times per second, and each change saves the layout. */
  const SAVE_EVERY_MS = 1500;
  const desktop = hasFeature("desktopApps");
  const available = desktop || hasFeature("webPanels");
  const coarse = Boolean(globalThis.matchMedia?.("(pointer: coarse)")?.matches);

  let view;
  let canvas;
  let input;
  /** "opening" | "open" | "closed" (the browser died) | "signIn" (its window is open) | "error" | "held" (another machine added it) | "agent" (it needs permission) */
  let status = $state("opening");
  let away = $state(available && !desktop && !openedHere.has(untrack(() => panelId)));
  let cleanSession = $state(cleanHere.has(untrack(() => panelId)));
  let error = $state("");
  let loading = $state(false);
  let page = $state({ back: false, forward: false });
  /** Where the page is now; `saved.url` follows it later, and not to an address the panel cannot keep. */
  let current = $state(null);
  /** `current` is only the start of a huge address: good to show, not to open. */
  let cut = $state(false);
  let title = "";
  const saving = atMostEvery(SAVE_EVERY_MS, (patch) => onState(patch));
  let dialog = $state(null);
  let okButton = $state(null);
  let menuOpen = $state(false);
  /** The menu to take the page out of capy; `outside` are the profiles of the user's browsers. */
  let outsideOpen = $state(false);
  let outside = $state([]);
  let outsideMenu = $state(null);
  let outsideButton = $state(null);
  let address = $state("");
  let editing = false;
  let size = null;
  let alive = true;
  let shown = false;
  /** New for every opening: events of an earlier one are ignored, and its goodbye too. */
  let viewer = null;
  /** An address entered while the browser was opening. */
  let wanted = null;

  const isAgent = $derived(isAgentProfile(saved.profile));
  const isClean = $derived(saved.profile === CLEAN || cleanSession || (isAgent && !desktop));
  /** The user lets the agent of this session act on the page. */
  let agentAllowed = $state(true);
  const profileLabel = $derived(isClean ? t("Sesión limpia") : isAgent ? t("Sesión del agente") : saved.profile);
  const externalUrl = $derived(!cut && /^https?:/i.test(current ?? "") ? current : panelUrl(saved.url));
  const canClean = $derived(!desktop && status === "error" && !isClean && error.includes("en uso"));

  async function allowAgent(allowed) {
    await invoke("browser_agent_allow", { profile: saved.profile, allowed }).catch((e) => onNotice(String(e)));
    agentAllowed = allowed;
    if (allowed && status !== "open") open();
  }

  $effect(() => {
    if (!editing) address = current ?? saved.url;
  });

  $effect(() => {
    focusTick;
    const field = isFocused && !editing ? (okButton ?? input) : null;
    untrack(() => field?.focus({ preventScroll: true }));
  });

  const run = (command, args = {}) => invoke(command, { panel: panelId, ...args }).catch((e) => status === "open" && onNotice(String(e)));
  const send = (event) => status === "open" && run("browser_input", { input: event });

  function measure() {
    const { width, height } = view.getBoundingClientRect();
    if (width < 1 || height < 1) return null;
    return { width: Math.max(1, Math.round(width / zoom)), height: Math.max(1, Math.round(height / zoom)), scale: (globalThis.devicePixelRatio || 1) * zoom };
  }

  const leave = (id) => invoke("browser_hide", { panel: panelId, viewer: id }).catch(() => {});

  async function open(url = saved.url) {
    if (!available || !alive || away) return;
    size = measure();
    if (!size) return;
    const mine = (viewer = crypto.randomUUID());
    shown = true;
    wanted = current = null;
    title = saved.title ?? "";
    status = "opening";
    error = "";
    dialog = null;
    const profile = isClean ? CLEAN : saved.profile;
    const events = new Channel();
    events.onmessage = (event) => mine === viewer && onEvent(event);
    try {
      await invoke("browser_open", { panel: panelId, browser: saved.browser, profile, url, viewer: mine, size, events });
      if (!alive) return leave(mine);
      if (mine !== viewer) return;
      if (!shown) return leave(mine);
      if (status === "opening") status = "open";
      if (wanted) run("browser_navigate", { url: wanted });
      wanted = null;
      refit?.();
    } catch (e) {
      if (mine !== viewer) return;
      status = "error";
      error = String(e);
    }
  }

  function openHere() {
    openedHere.add(panelId);
    away = false;
    if (saved.held) onState({ held: undefined });
    open();
  }

  function openClean() {
    cleanHere.add(panelId);
    cleanSession = true;
    open();
  }

  function onEvent(event) {
    if (event.kind === "frame") return draw();
    if (event.kind === "loading") loading = event.on;
    if (event.kind === "dialog") dialog = event.type ? event : null;
    if (event.kind === "popup") onPopup(event.url);
    if (event.kind === "files") pickFiles(event);
    if (event.kind === "page") {
      if ("back" in event) page = { back: event.back, forward: event.forward };
      title = event.title ?? (event.url === (current ?? saved.url) ? title : "");
      current = event.url;
      cut = !event.saveable && event.url.length >= MAX_SHOWN;
      // The page of a browser is its own: the saved address is the one of the panel of everyone.
      if (!desktop || wanted || !event.saveable) saving.drop();
      else if (event.url !== saved.url || title !== saved.title) saving.push({ url: event.url, title });
    }
    if (event.kind === "closed") {
      status = { signIn: "signIn", agent: "agent" }[event.reason] ?? "closed";
      loading = false;
      dialog = null;
    }
  }

  let drawing = false;
  let again = false;
  /** Takes the last picture, which is also what lets the browser send the next one. */
  async function draw() {
    if (drawing || document.hidden) return (again = true);
    drawing = true;
    again = false;
    try {
      const bytes = await invoke("browser_frame", { panel: panelId });
      if (alive && bytes.byteLength) {
        const picture = await createImageBitmap(new Blob([bytes], { type: "image/jpeg" }));
        if (canvas) {
          if (canvas.width !== picture.width || canvas.height !== picture.height) {
            canvas.width = picture.width;
            canvas.height = picture.height;
            canvas.style.width = `${picture.width / (globalThis.devicePixelRatio || 1)}px`;
          }
          canvas.getContext("2d").drawImage(picture, 0, 0);
        }
        picture.close();
      }
    } catch {
      // Closed between the event and the call; the "closed" event says why.
    }
    drawing = false;
    if (again && alive) draw();
  }

  async function pickFiles({ request, multiple }) {
    if (!desktop) return run("browser_files", { request, paths: [] });
    const picked = await openDialog({ multiple, title: t("Elegir archivos para {host}", { host: panelTitle({ url: current ?? saved.url }) }) }).catch(() => null);
    run("browser_files", { request, paths: picked == null ? [] : [picked].flat() });
  }

  function answer(accept) {
    dialog = null;
    run("browser_dialog", { accept });
    input?.focus({ preventScroll: true });
  }

  function go() {
    const url = panelUrl(address);
    if (!url) return onNotice(t("Un panel solo abre direcciones https o http locales."));
    editing = false;
    current = null;
    saving.drop();
    onState({ url, title: "", held: undefined });
    if (status === "open") run("browser_navigate", { url });
    else if (status === "opening") wanted = url;
    else if (status !== "signIn") open(url);
    input?.focus({ preventScroll: true });
  }

  function toggleOutside() {
    outsideOpen = !outsideOpen;
    if (!outsideOpen) return;
    // The first choice is «the last one used», which is what the window does.
    invoke("web_browsers").then((found) => (outside = profileOptions({ window: true }, [], found, t).slice(1))).catch((e) => onNotice(String(e)));
  }

  function openOutside(choice = null) {
    outsideOpen = false;
    onOpenWindow(!cut && /^https?:/i.test(current ?? "") ? current : saved.url, choice);
  }

  async function signIn() {
    if (isClean) return onNotice(t("Una sesión limpia no guarda el inicio de sesión: elige un perfil."));
    invoke("browser_sign_in", { browser: saved.browser, profile: saved.profile, url: (!cut && panelUrl(current)) || saved.url }).catch((e) => onNotice(String(e)));
  }

  // One message per screen refresh for moves and scrolls; a click sends the pending ones first.
  let pendingMove = null;
  let pendingWheel = null;
  let queued = 0;
  function flush() {
    cancelAnimationFrame(queued);
    queued = 0;
    if (pendingMove) send(pendingMove);
    if (pendingWheel) send(pendingWheel);
    pendingMove = pendingWheel = null;
  }
  const queue = () => (queued ||= requestAnimationFrame(flush));
  const rect = () => view.getBoundingClientRect();

  const fingers = new TouchScroll();
  let touchScrolled = false;
  let suppressMouseUntil = 0;

  function touchPoint(e) {
    return e.changedTouches?.[0] ?? e.touches?.[0] ?? null;
  }
  function onTouchStart(e) {
    const point = touchPoint(e);
    if (!point) return;
    fingers.start(point.identifier, point.clientY);
    touchScrolled = false;
    suppressMouseUntil = 0;
  }
  function onTouchMove(e) {
    const point = touchPoint(e);
    if (!point) return;
    const pixels = fingers.move(point.identifier, point.clientY);
    if (!pixels) return;
    touchScrolled = true;
    pendingWheel = wheelInput(
      { clientX: point.clientX, clientY: point.clientY, deltaX: 0, deltaY: pixels, deltaMode: 0, altKey: e.altKey, ctrlKey: e.ctrlKey, metaKey: e.metaKey, shiftKey: e.shiftKey },
      rect(),
      zoom,
      pendingWheel,
    );
    queue();
  }
  function onTouchEnd() {
    fingers.end();
    if (touchScrolled) {
      touchScrolled = false;
      suppressMouseUntil = performance.now() + 1000;
      return;
    }
    onFocusRequest();
    (okButton ?? input)?.focus({ preventScroll: true });
  }
  function onTouchCancel() {
    fingers.end();
    touchScrolled = false;
  }

  let pressed = false;
  function onMouseDown(e) {
    if (performance.now() < suppressMouseUntil) return;
    e.preventDefault();
    onFocusRequest();
    (okButton ?? input)?.focus({ preventScroll: true });
    if (dialog) return;
    flush();
    pressed = true;
    send(mouseInput("pressed", e, rect(), zoom));
  }
  function onMouseMove(e) {
    // While a button is held the drag goes on outside the panel, as in a browser.
    if (!pressed && !view.contains(e.target)) return;
    pendingMove = mouseInput("moved", e, rect(), zoom);
    queue();
  }
  function onMouseUp(e) {
    if (!pressed) return;
    pressed = e.buttons !== 0;
    flush();
    send(mouseInput("released", e, rect(), zoom));
  }
  function onWheel(e) {
    if (e.ctrlKey) return;
    e.preventDefault();
    pendingWheel = wheelInput(e, rect(), zoom, pendingWheel);
    queue();
  }

  async function clipboard(action) {
    try {
      if (action === "paste") {
        const text = await readText();
        if (text) send({ type: "text", text });
        return;
      }
      const text = await invoke("browser_copy", { panel: panelId });
      if (!text) return;
      await writeText(text);
      if (action === "cut") for (const down of [true, false]) send({ type: "key", down, key: "Delete", code: "Delete", keyCode: 46, text: null, modifiers: 0, repeat: false });
    } catch (e) {
      onNotice(String(e));
    }
  }

  function onKeyDown(e) {
    if (isComposing(e)) return;
    sendComposed();
    e.preventDefault();
    const action = clipboardAction(e);
    if (action) return e.repeat && action !== "paste" ? undefined : clipboard(action);
    send(keyInput(true, e));
  }
  function onKeyUp(e) {
    if (isComposing(e) || clipboardAction(e)) return;
    e.preventDefault();
    send(keyInput(false, e));
  }
  /** Text the keys did not send: accents, input methods, the emoji picker. */
  function onInput(e) {
    if (coarse) {
      if (e.isComposing) return;
      const pasted = e.inputType?.startsWith("insert") ? input.value.replaceAll(PAD[0], "") : "";
      const typed = textInput(e) ?? (pasted ? { type: "text", text: pasted } : []);
      for (const event of [typed].flat()) send(event);
      input.value = PAD;
      return;
    }
    if (e.isComposing) return;
    const text = input.value;
    input.value = "";
    if (text) send({ type: "text", text });
  }

  let composed = 0;
  /** What was composed goes before the key that follows it. */
  function sendComposed() {
    if (!composed) return;
    clearTimeout(composed);
    composed = 0;
    if (input) onInput({ isComposing: false, inputType: "insertCompositionText", target: input });
  }
  const onCompositionEnd = () => (composed = setTimeout(sendComposed, 0));

  onMount(() => {
    if (!available) return;
    if (coarse && input) input.value = PAD;
    let timer = 0;
    const fit = () => {
      const next = measure();
      if (!next) {
        // No room left to draw in.
        if (shown) leave(viewer);
        shown = false;
        return;
      }
      if (!shown) return status === "held" || away ? undefined : open();
      if (status === "open" && JSON.stringify(next) !== JSON.stringify(size)) {
        size = next;
        run("browser_resize", { size });
      }
    };
    const later = () => {
      clearTimeout(timer);
      timer = setTimeout(fit, RESIZE_DELAY_MS);
    };
    const observer = new ResizeObserver(later);
    observer.observe(view);
    const onVisible = () => !document.hidden && again && draw();
    document.addEventListener("visibilitychange", onVisible);
    const signedIn = listen("browser-signed-in", ({ payload }) => {
      if (!away && status !== "open" && status !== "held" && payload.browser === saved.browser && payload.profile === saved.profile) open();
    });
    const back = listen("connection-back", () => !away && shown && open((!cut && panelUrl(current ?? "")) || saved.url));
    if (saved.held) status = "held";
    else if (!away) open();
    refit = later;
    return () => {
      alive = false;
      clearTimeout(timer);
      cancelAnimationFrame(queued);
      observer.disconnect();
      document.removeEventListener("visibilitychange", onVisible);
      for (const one of [signedIn, back]) one.then((stop) => stop());
      if (viewer) leave(viewer);
      saving.flush();
    };
  });

  let refit = null;
  $effect(() => {
    zoom;
    refit?.();
  });
</script>

<svelte:window onmousemove={onMouseMove} onmouseup={onMouseUp} onmousedowncapture={(e) => outsideOpen && !outsideMenu?.contains(e.target) && !outsideButton?.contains(e.target) && (outsideOpen = false)} onkeydown={(e) => outsideOpen && e.key === "Escape" && (outsideOpen = false)} />

<PanelFrame title={panelTitle(saved)} subtitle={available ? profileLabel : ""} subtitleIsPath={false} icon={panelIcon({ type: "panel", id: panelId, kind: "browser", state: saved }, { agent: null, iconsReady: true })} {focused} zoom={available ? zoom : null} {onZoom} {onFocusRequest} {controls}>
  <div class="browser">
    {#if available}
      <div class="bar">
        <button title={t("Atrás")} aria-label={t("Atrás")} disabled={!page.back} onclick={() => run("browser_go", { step: -1 })}><Icon name="chevronLeft" size={14} /></button>
        <button title={t("Adelante")} aria-label={t("Adelante")} disabled={!page.forward} onclick={() => run("browser_go", { step: 1 })}><Icon name="chevronRight" size={14} /></button>
        <button class:loading title={t("Recargar")} aria-label={t("Recargar")} disabled={status !== "open"} onclick={() => run("browser_reload")}><Icon name="refresh" size={13} /></button>
        <input
          class="address"
          spellcheck="false"
          aria-label={t("Dirección")}
          bind:value={address}
          onfocus={(e) => { editing = true; onFocusRequest(); e.currentTarget.select(); }}
          onblur={() => { editing = false; address = current ?? saved.url; }}
          onkeydown={(e) => {
            if (e.key === "Enter") { e.preventDefault(); go(); }
            if (e.key === "Escape") { e.preventDefault(); address = current ?? saved.url; input?.focus(); }
          }}
        />
        <button class="fold" title={t("Más acciones")} aria-label={t("Más acciones")} aria-expanded={menuOpen} onclick={() => (menuOpen = !menuOpen)}><Icon name="more" size={14} /></button>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <span class="extra" class:open={menuOpen} onclick={() => (menuOpen = false)}>
        {#if desktop}
        {#if !isAgent}
        <button title={t("Cambiar de navegador o perfil…")} aria-label={t("Cambiar de navegador o perfil…")} onclick={onChangeBrowser}><Icon name="swap" size={13} /></button>
        <button title={isClean ? t("Una sesión limpia no guarda el inicio de sesión: elige un perfil.") : t("Iniciar sesión: abre este perfil en una ventana normal; al cerrarla, el panel continúa")} aria-label={t("Iniciar sesión")} disabled={isClean || status === "signIn"} onclick={signIn}><Icon name="user" size={13} /></button>
        {/if}
        <button bind:this={outsideButton} title={outsideOpen ? null : t("Abrir en tu navegador: ventana o perfil…")} aria-label={t("Abrir en tu navegador: ventana o perfil…")} aria-expanded={outsideOpen} onclick={toggleOutside}><Icon name="external" size={13} /></button>
        {:else}
        <a class="external" href={externalUrl} target="_blank" rel="noopener noreferrer" title={t("Abrir en una pestaña nueva")} aria-label={t("Abrir en una pestaña nueva")} onclick={(e) => e.stopPropagation()}><Icon name="external" size={13} /></a>
        {/if}
        </span>
      </div>
      {#if desktop && outsideOpen}
        <div class="outside" bind:this={outsideMenu}>
          <button onclick={() => openOutside()}><Icon name="external" size={13} /> {t("Abrir en una ventana")}</button>
          {#if outside.length}<p>{t("Abrir en un navegador y perfil")}</p>{/if}
          {#each outside as choice (choice.value)}
            <button title={[choice.label, choice.hint].filter(Boolean).join("\n")} onclick={() => openOutside(profileFrom(choice.value))}><Icon name="user" size={13} /> <span>{choice.label}</span></button>
          {/each}
        </div>
      {/if}
      {#if isAgent && !desktop}
        <div class="agent note">
          <Icon name="agents" size={13} />
          <span>{t("La página del agente está en capy de escritorio.")}</span>
        </div>
      {/if}
      {#if isAgent && desktop && status === "open"}
        <div class="agent" class:stopped={!agentAllowed}>
          <Icon name="agents" size={13} />
          <span>{agentAllowed ? t("Un agente controla esta página") : t("Detuviste al agente; la página sigue abierta para ti")}</span>
          <button onclick={() => allowAgent(!agentAllowed)}>{agentAllowed ? t("Detener") : t("Permitir")}</button>
        </div>
      {/if}
    {/if}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="view" class:touch={coarse} bind:this={view} onmousedown={onMouseDown} onwheel={onWheel} ontouchstart={onTouchStart} ontouchmove={onTouchMove} ontouchend={onTouchEnd} ontouchcancel={onTouchCancel} oncontextmenu={(e) => e.preventDefault()}>
      <canvas bind:this={canvas} class:off={status !== "open"}></canvas>
      <textarea bind:this={input} aria-label={panelTitle(saved)} autocapitalize="off" autocomplete="off" spellcheck="false" onkeydown={onKeyDown} onkeyup={onKeyUp} oninput={onInput} oncompositionend={onCompositionEnd}></textarea>
    </div>
    {#if !available}
      <div class="message"><p>{t("Los paneles web solo se ven en la app de escritorio.")}</p></div>
    {:else if away}
      <div class="message" role="status">
        <p>{t("Abrir esta página en el navegador de esta máquina:")}</p>
        <p><code>{saved.url}</code></p>
        <div class="actions"><button class="primary" onclick={openHere}>{t("Abrir aquí")}</button></div>
      </div>
    {:else if status !== "open"}
      <div class="message" role="status">
        {#if status === "opening"}<p>{t("Abriendo el navegador…")}</p>
        {:else if status === "held"}
          <p>{t("Este panel llegó del servidor del espacio. Se abrirá en esta máquina, con el perfil «{profile}»:", { profile: profileLabel })}</p>
          <p><code>{saved.url}</code></p>
          <div class="actions"><button onclick={() => { onState({ held: undefined }); open(); }}>{t("Cargar la página")}</button></div>
        {:else if status === "agent"}
          <p>{t("Un agente quiere usar la web en este panel, con una sesión propia, sin tus cuentas. Podrá abrir páginas, leerlas y actuar en ellas:")}</p>
          <p><code>{saved.url}</code></p>
          <div class="actions"><button onclick={() => allowAgent(true)}>{t("Permitir")}</button></div>
        {:else if status === "signIn"}<p>{t("Inicia sesión en la ventana que se abrió. Al cerrarla, el panel continúa.")}</p>
        {:else}
          <p class:error={status === "error"}>{status === "error" ? error : t("El navegador se cerró.")}</p>
          <div class="actions">
            <button onclick={() => open()}>{t("Volver a abrir")}</button>
            {#if canClean}<button onclick={openClean}>{t("Abrir con una sesión limpia")}</button>{/if}
            {#if desktop && !isAgent}<button onclick={onChangeBrowser}>{t("Cambiar de navegador o perfil…")}</button>{/if}
          </div>
        {/if}
      </div>
    {/if}
    {#if dialog}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div class="dialog" role="alertdialog" tabindex="-1" aria-labelledby="{panelId}-from" aria-describedby="{panelId}-says" onkeydown={(e) => { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); answer(false); } }}>
        <p class="from" id="{panelId}-from">{t("La página {host} dice:", { host: dialog.from || "?" })}</p>
        <p id="{panelId}-says">{dialog.message}</p>
        <div class="actions">
          {#if dialog.type === "confirm"}<button onclick={() => answer(false)}>{t("Cancelar")}</button>{/if}
          <button class="primary" bind:this={okButton} onclick={() => answer(true)}>{t("Aceptar")}</button>
        </div>
      </div>
    {/if}
  </div>
</PanelFrame>

<style>
  .browser { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg); }
  .bar { position: relative; display: flex; align-items: center; gap: 2px; height: 30px; padding: 0 6px; flex-shrink: 0; border-bottom: 1px solid var(--line); }
  .bar button { display: grid; place-items: center; flex-shrink: 0; width: 24px; height: 22px; padding: 0; border: 0; border-radius: var(--radius-ctl); background: none; color: var(--fg-muted); cursor: pointer; transition: background var(--ease), color var(--ease); }
  .bar button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .bar button:disabled { opacity: 0.4; cursor: default; }
  .bar .external { display: grid; place-items: center; flex-shrink: 0; width: 24px; height: 22px; color: var(--fg-muted); text-decoration: none; transition: background var(--ease), color var(--ease); }
  .bar .external:hover { background: var(--bg-hover); color: var(--fg); }
  .bar .loading { color: var(--accent); }
  .extra { display: contents; }
  .bar .fold { display: none; }
  @container pane (max-width: 340px) {
    .bar .fold { display: grid; }
    .extra { display: none; }
    .extra.open { position: absolute; z-index: 2; right: 6px; top: 28px; display: flex; gap: 2px; padding: 4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); }
  }
  .outside { position: absolute; z-index: 3; right: 6px; top: 30px; display: flex; flex-direction: column; min-width: 190px; max-width: calc(100% - 12px); max-height: calc(100% - 38px); overflow-y: auto; padding: 4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); }
  .outside p { margin: 6px 8px 2px; font-size: 11px; color: var(--fg-muted); font-weight: 600; }
  .outside button { display: flex; align-items: center; gap: 8px; flex-shrink: 0; height: var(--row-h); padding: 0 8px; border: 0; border-radius: var(--radius-ctl); background: none; color: var(--fg); font: inherit; font-size: 12px; text-align: left; cursor: pointer; transition: background var(--ease); }
  .outside button:hover { background: var(--bg-hover); }
  .outside span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .agent { display: flex; align-items: center; gap: 6px; min-height: 26px; padding: 2px 8px; flex-shrink: 0; border-bottom: 1px solid var(--line); font-size: 11px; color: var(--accent); }
  .agent.stopped { color: var(--fg-muted); }
  .agent span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .agent button { height: 20px; padding: 0 8px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-selected); color: var(--fg); font: inherit; cursor: pointer; }
  .agent button:hover { background: var(--bg-hover); }
  .address { flex: 1; min-width: 0; height: 22px; margin: 0 4px; padding: 0 8px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-app); color: var(--fg); font-family: var(--font-mono); font-size: 11px; outline: none; text-overflow: ellipsis; }
  .address:focus { border-color: var(--accent); }
  .view { position: relative; flex: 1; min-height: 0; overflow: hidden; }
  .view.touch { touch-action: none; }
  canvas { display: block; }
  canvas.off { opacity: 0.08; }
  textarea { position: absolute; left: 0; bottom: 0; width: 1px; height: 1px; padding: 0; border: 0; opacity: 0; resize: none; outline: none; pointer-events: none; }
  .message { position: absolute; inset: 30px 0 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; padding: 16px; text-align: center; font-size: 12px; color: var(--fg-muted); }
  .message p, .dialog p { margin: 0; overflow-wrap: anywhere; }
  .message code { font-family: var(--font-mono); color: var(--fg); }
  .from { font-weight: 600; color: var(--fg-muted); }
  .error { color: var(--danger); }
  .dialog { position: absolute; left: 12px; right: 12px; top: 40px; max-width: 420px; max-height: 60%; overflow: auto; margin: 0 auto; padding: 12px 14px; display: flex; flex-direction: column; gap: 10px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop); font-size: 12px; white-space: pre-wrap; }
  .actions { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; }
  .dialog .actions { justify-content: flex-end; }
  .actions button { min-height: 26px; padding: 4px 12px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-selected); color: var(--fg); font: inherit; cursor: pointer; }
  .actions button:hover { background: var(--bg-hover); }
  .actions .primary { background: var(--accent); border-color: transparent; color: var(--accent-fg); font-weight: 600; }
  .actions .primary:hover { background: var(--accent); filter: brightness(1.1); }
</style>
