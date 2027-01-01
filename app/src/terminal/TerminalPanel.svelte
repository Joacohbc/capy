<script module>
  // Bench hooks run in a single terminal even when the layout holds several.
  let benchClaimed = false;
</script>

<script>
  import { openLink as followLink } from "@/lib/links.js";
  import { onMount, untrack } from "svelte";
  import { invoke, Channel } from "@/lib/ipc.js";
  import { onSshConnected } from "@/remote/status.js";
  import { readText, writeText } from "@/lib/clipboard.js";
  import { hasFeature, uploadUrl } from "@/lib/platform.js";
  import { attachAsked, pastedImageName, pathsLine, transferFiles, uploadAll } from "@/lib/upload.js";
  import { TerminalRenderer } from "@/terminal/renderer.js";
  import {
    decodeFrame, MODE_ALT_SCREEN, MODE_APP_CURSOR, MODE_BRACKETED_PASTE, MODE_FOCUS_EVENTS, MODE_MOUSE, MODE_MOUSE_DRAG,
    MODE_MOUSE_MOTION,
  } from "@/terminal/frame.js";
  import { linkTarget } from "@/terminal/links.js";
  import { encodeKey, encodePaste, pasteNeedsConfirm, wantsRemoteImagePaste } from "@/terminal/keys.js";
  import { LiveInput } from "@/terminal/ime.js";
  import { armedKey, keyEvent, NO_MODIFIERS, TouchScroll } from "@/terminal/touch.js";
  import TouchKeys from "@/terminal/TouchKeys.svelte";
  import { encodeMouse, WHEEL_DOWN, WHEEL_UP } from "@/terminal/mouse.js";
  import { terminalPalette } from "@/lib/theme.js";
  import { benchConfig, mark, percentile } from "@/lib/bench.js";
  import { resumeArgv, resumeCommand, shortConversationId } from "@/agents/recovery.js";
  import { t, tn } from "@/lib/i18n.js";
  import Icon from "@/lib/Icon.svelte";

  const MIN_PULL_INTERVAL_MS = 8;
  const RESIZE_DEBOUNCE_MS = 30;

  let {
    sessionId = null,
    remoteHost = null,
    cwd = null,
    argv = null,
    run = null,
    keepOpen = true,
    // Typed into a fresh shell without Enter: the user reviews it before running it.
    draft = null,
    closeOnExit = false,
    focused = true,
    focusTick = 0,
    themeTick = 0,
    zoom = 1,
    passthrough = false,
    // capy-web on a touch screen: live typing, finger scroll and the key bar.
    touch = false,
    keyboardOpen = false,
    onExitPassthrough = () => {},
    agent = null,
    restoreScrollback = true,
    onSession = () => {},
    onTitle = () => {},
    onClosed = () => {},
    onFocusRequest = () => {},
    onOpenFile = () => {},
    onNotice = () => {},
    // Bumped by the panel menu's "attach": opens the file picker (capy-web only).
    attach = 0,
  } = $props();

  let host;
  let canvas;
  let input;
  let status = $state("connecting");
  let exitCode = $state(null);
  let scrollOffset = $state(0);
  let savedRecovery = $state(null);
  let pendingPaste = $state(null);
  let errorText = $state("");

  let renderer;
  let id = null;
  let disposed = false;
  let inflight = false;
  let pending = false;
  let forceFull = true;
  let lastPull = 0;
  let pullTimer = null;
  let resizeTimer = null;
  // The size this panel last asked capyd for; the frame's size may be another client's (D40).
  let sent = { cols: 0, rows: 0 };
  let frameWaiter = null;
  let selecting = false;
  let selectionMoved = false;
  let mouseDragging = false;
  let dragButton = 0;
  let lastMouseCell = null;
  let lastMotionCell = null;
  let hoverUri = $state(null);
  let pointer = null;
  let wheelAccumulator = 0;

  // Tauri closes a channel's JS callback once its Rust side is dropped (e.g. a failed attach), so
  // every invoke that registers for events gets a fresh channel.
  function eventChannel() {
    const channel = new Channel();
    channel.onmessage = onEvent;
    return channel;
  }

  function onEvent(event) {
    switch (event.kind) {
      case "dirty": return schedulePull();
      case "title": return onTitle(event.title);
      case "exited":
        status = "exited";
        exitCode = event.code;
        // A shell the user left with `exit` closes like in any terminal; failures stay visible.
        if (closeOnExit && event.code === 0) return close();
        return schedulePull();
      case "disconnected": status = "disconnected"; return;
      // A new daemon connection is a new client to capyd (D40): announce the size again.
      case "reconnected": status = "running"; forceFull = true; handleResize(true); return schedulePull();
      case "gone": status = "gone"; return;
    }
  }

  const send = (data) => id !== null && data && invoke("term_input", { host: remoteHost, id, data });

  async function pull() {
    if (id === null || disposed) return;
    if (inflight) { pending = true; return; }
    inflight = true;
    lastPull = performance.now();
    const full = forceFull;
    forceFull = false;
    try {
      const frame = decodeFrame(await invoke("term_frame", { host: remoteHost, id, full }));
      renderer.apply(frame);
      refreshLinkHover();
      placeInput();
      scrollOffset = frame.displayOffset;
      afterFrame();
    } catch (e) {
      errorText = String(e);
    }
    inflight = false;
    if (pending) { pending = false; schedulePull(); }
  }

  function schedulePull() {
    if (pullTimer) return;
    const wait = Math.max(0, MIN_PULL_INTERVAL_MS - (performance.now() - lastPull));
    pullTimer = setTimeout(() => { pullTimer = null; pull(); }, wait);
  }

  function gridSize() {
    const style = getComputedStyle(host);
    const width = host.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    const height = host.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom);
    return renderer.gridFor(width, height);
  }

  async function spawnFresh({ spawnCwd = cwd, typeLine = null, restoreFrom = null } = {}) {
    const { cols, rows } = gridSize();
    try {
      const effectiveArgv = typeLine ? [] : run && !keepOpen ? ["bash", "-lc", run] : argv;
      const info = await invoke("term_spawn", { host: remoteHost, cwd: spawnCwd, argv: effectiveArgv, restoreFrom, cols, rows, events: eventChannel() });
      id = info.id;
      sent = { cols, rows };
      status = "running";
      savedRecovery = null;
      const line = typeLine ?? (run && keepOpen ? run : null);
      if (line) send(line + "\r");
      else if (draft) send(draft);
      onSession(info);
      pull();
      return true;
    } catch (e) {
      status = "error";
      errorText = String(e);
      return false;
    }
  }

  async function connect() {
    const { cols, rows } = gridSize();
    let restoreFrom = null;
    if (sessionId !== null) {
      try {
        const info = await invoke("term_attach", { host: remoteHost, id: sessionId, events: eventChannel() });
        id = info.id;
        status = info.alive ? "running" : "exited";
        exitCode = info.exit_code;
        await sendSize(cols, rows);
        onSession(info);
        if (info.title) onTitle(info.title);
        forceFull = true;
        return pull();
      } catch {
        const saved = await invoke("term_saved_session", { host: remoteHost, id: sessionId }).catch(() => null);
        if (saved?.agent && resumeArgv(saved.agent, saved.conversation_id)) {
          savedRecovery = saved;
          status = "gone";
          return;
        }
        if (saved?.has_scrollback && restoreScrollback) {
          restoreFrom = saved.session_id;
        }
      }
    }
    const ok = await spawnFresh({ restoreFrom });
    if (ok && restoreFrom !== null) invoke("term_clear_saved_session", { host: remoteHost, id: restoreFrom }).catch(() => {});
  }

  async function recoverSession(resumeAgent) {
    const saved = savedRecovery;
    if (!saved) return restart();
    onFocusRequest();
    savedRecovery = null;
    status = "connecting";
    // Typed into a login shell rather than spawned directly: the agent then gets the PATH the
    // user's profile builds (nvm, pnpm…), not capyd's, and the terminal survives when it exits.
    const typeLine = resumeAgent ? resumeCommand(saved.agent, saved.conversation_id, saved.config_dir) : null;
    const restoreFrom = restoreScrollback && saved.has_scrollback ? saved.session_id : null;
    const ok = await spawnFresh({ spawnCwd: saved.cwd ?? cwd, typeLine, restoreFrom });
    if (ok) {
      invoke("term_clear_saved_session", { host: remoteHost, id: saved.session_id }).catch(() => {});
    } else {
      savedRecovery = saved;
      status = "gone";
    }
    input?.focus();
  }

  // Always announced, even when it matches the PTY: capyd only applies a client's own size (D40).
  async function sendSize(cols, rows) {
    sent = { cols, rows };
    await invoke("term_resize", { host: remoteHost, id, cols, rows });
  }

  function handleResize(force = false) {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(async () => {
      if (id === null) return;
      const { cols, rows } = gridSize();
      if (!force && cols === sent.cols && rows === sent.rows) return;
      await sendSize(cols, rows);
      forceFull = true;
      schedulePull();
    }, RESIZE_DEBOUNCE_MS);
  }

  async function copySelection() {
    const text = await invoke("term_selection_text", { host: remoteHost, id });
    if (text) await writeText(text);
  }

  /** Uploads a clipboard image to the SSH space and pastes its path; `false` if there is none. */
  async function pasteRemoteImage() {
    if (!remoteHost) return false;
    try {
      const path = await invoke("term_paste_image", { host: remoteHost });
      if (!path) return false;
      send(encodePaste(path, renderer.modes & MODE_BRACKETED_PASTE));
      restartLive();
      return true;
    } catch (err) {
      onNotice(String(err));
      return true;
    }
  }

  async function paste() {
    const text = await readText().catch(() => "");
    if (!text) return pasteRemoteImage();
    pasteText(text);
  }

  // In a browser the page cannot take Ctrl+Shift+C (DevTools) nor read the clipboard without a
  // permission prompt: Ctrl+Shift+V is the browser's own paste, and Alt+C / Alt+V (or the
  // palette) copy and paste through the clipboard API.
  const browser = !hasFeature("window");

  // Files for the agent (pasted image, dropped or attached file) go up to the machine and
  // their paths are typed, which agents such as Claude Code attach.
  const canUpload = browser && !!uploadUrl();
  let dropping = $state(false);
  let fileInput = $state();

  async function handFiles(files) {
    if (!files.length || !canUpload) return;
    onNotice(tn(files.length, "Subiendo 1 archivo…", "Subiendo {n} archivos…"));
    try {
      const paths = await uploadAll(files);
      onNotice("");
      pasteText(`${pathsLine(paths)} `);
    } catch (err) {
      onNotice(String(err?.message ?? err));
    }
    input?.focus();
  }

  function onPaste(e) {
    if (!browser) return;
    e.preventDefault();
    const text = e.clipboardData?.getData("text/plain") ?? "";
    if (text) return pasteText(text);
    const images = transferFiles(e.clipboardData).map((f) => new File([f], pastedImageName(f.type), { type: f.type }));
    handFiles(images);
  }

  /** Alt+V in a browser: an image on the clipboard is uploaded, otherwise its text is pasted. */
  async function browserPaste() {
    const items = await navigator.clipboard?.read?.().catch(() => null);
    for (const item of items ?? []) {
      const type = item.types.find((ty) => ty.startsWith("image/"));
      if (type && !item.types.includes("text/plain")) {
        const blob = await item.getType(type);
        return handFiles([new File([blob], pastedImageName(type), { type })]);
      }
    }
    const text = await readText().catch(() => "");
    if (text) pasteText(text);
  }

  function onDragOver(e) {
    if (!canUpload || !e.dataTransfer?.types?.includes("Files")) return;
    e.preventDefault();
    dropping = true;
  }

  function onDrop(e) {
    if (!canUpload || !e.dataTransfer?.types?.includes("Files")) return;
    e.preventDefault();
    dropping = false;
    handFiles(transferFiles(e.dataTransfer));
  }

  // The request counter outlives this panel (a tab switch remounts it): act only on a rise.
  let attachSeen = untrack(() => attach);
  $effect(() => {
    if (!canUpload || !attachAsked(attachSeen, attach)) return;
    attachSeen = attach;
    untrack(() => fileInput?.click());
  });

  function pasteText(text) {
    // What follows is typed after the paste: a later correction must not reach into it.
    restartLive();
    const bracketed = renderer.modes & MODE_BRACKETED_PASTE;
    if (pasteNeedsConfirm(text, bracketed)) {
      pendingPaste = text;
      return;
    }
    send(encodePaste(text, bracketed));
  }

  function confirmPaste(accept) {
    restartLive();
    if (accept && pendingPaste) send(encodePaste(pendingPaste, false));
    pendingPaste = null;
    input.focus();
  }

  function scrollToBottom() {
    invoke("term_scroll", { host: remoteHost, id, lines: -scrollOffset });
  }

  const live = new LiveInput();
  const fingers = new TouchScroll();
  let armed = $state.raw(NO_MODIFIERS);

  /** Keeps the text field on the cursor: phones scroll to it and place their suggestions there. */
  function placeInput() {
    if (!touch || !input) return;
    input.style.left = `${renderer.cursor.col * renderer.cellWidth}px`;
    input.style.top = `${renderer.cursor.row * renderer.cellHeight}px`;
  }

  function restartLive() {
    if (touch && input) input.value = live.reset();
  }

  /** Sends what changed in the text field, whatever the keyboard did to it. */
  function syncLive(composing) {
    const { erase, insert } = live.sync(input.value);
    if (erase) send("\x7f".repeat(erase));
    const chord = armedKey(insert, armed);
    if (erase || insert) armed = NO_MODIFIERS;
    if (chord) {
      send(encodeKey(chord, renderer.modes) ?? insert);
      return restartLive();
    }
    if (insert === "\n") {
      send("\r");
      return restartLive();
    }
    // The keyboard's own clipboard inserts whole texts without a paste event.
    if (insert.includes("\n")) {
      pasteText(insert);
      return restartLive();
    }
    if (insert) send(insert);
    if (!composing && live.stale) restartLive();
  }

  function pressTouchKey(key) {
    const data = encodeKey(keyEvent(key, armed), renderer.modes);
    armed = NO_MODIFIERS;
    if (status === "exited" || status === "gone") return onKeyDown(new KeyboardEvent("keydown", { key: key.key }));
    send(data);
    restartLive();
  }

  function toggleModifier(name) {
    const next = { ...armed, [name]: !armed[name] };
    armed = next.ctrl || next.alt ? next : NO_MODIFIERS;
  }

  function touchPaste() {
    if (navigator.clipboard?.readText) return browserPaste();
    onNotice(t("El navegador no deja leer el portapapeles en una conexión sin HTTPS: usa el botón de pegar del teclado."));
  }

  /** Opens the phone's keyboard; a field that kept the focus after hiding it must lose it first. */
  function focusInput() {
    if (touch && !keyboardOpen && document.activeElement === input) input.blur();
    input.focus({ preventScroll: true });
  }

  function onKeyDown(e) {
    if (status === "exited" || status === "gone") {
      if (e.key === "Enter") { e.preventDefault(); if (savedRecovery) recoverSession(true); else restart(); }
      if (e.key === "Escape") { e.preventDefault(); close(); }
      return;
    }
    const ctrlShift = e.ctrlKey && e.shiftKey && !e.altKey;
    if (browser && ((ctrlShift && (e.code === "KeyC" || e.code === "KeyV")) || (e.shiftKey && e.key === "Insert"))) return;
    // The browser's own copy/paste chords are taken (DevTools, native paste): Alt+C / Alt+V instead.
    const altOnly = e.altKey && !e.ctrlKey && !e.shiftKey && !e.metaKey;
    if (browser && altOnly && e.code === "KeyC") { e.preventDefault(); return copySelection(); }
    if (browser && altOnly && e.code === "KeyV") { e.preventDefault(); return browserPaste(); }
    if (ctrlShift && e.code === "KeyC") { e.preventDefault(); return copySelection(); }
    if ((ctrlShift && e.code === "KeyV") || (e.shiftKey && e.key === "Insert")) { e.preventDefault(); return paste(); }
    if (e.shiftKey && (e.key === "PageUp" || e.key === "PageDown") && !(renderer.modes & MODE_ALT_SCREEN)) {
      e.preventDefault();
      return invoke("term_scroll", { host: remoteHost, id, lines: (e.key === "PageUp" ? 1 : -1) * (renderer.rows - 1) });
    }
    if (ctrlShift) return;
    if (wantsRemoteImagePaste(e, { remote: remoteHost, agent })) {
      e.preventDefault();
      return pasteRemoteImage().then((pasted) => pasted || send("\x16"));
    }
    const chord = armed !== NO_MODIFIERS && !e.isComposing && !e.metaKey;
    const pressed = chord ? keyEvent({ key: e.key, ctrl: e.ctrlKey, shift: e.shiftKey }, { ctrl: armed.ctrl, alt: armed.alt || e.altKey }) : e;
    const data = encodeKey(pressed, renderer.modes);
    if (data === null) return;
    armed = NO_MODIFIERS;
    e.preventDefault();
    send(data);
    restartLive();
  }

  function onInput(e) {
    if (touch) return syncLive(e.isComposing);
    if (e.isComposing) return;
    send(input.value);
    input.value = "";
  }

  function onCompositionEnd() {
    if (touch) return syncLive(false);
    send(input.value);
    input.value = "";
  }

  function cellFromEvent(e) {
    const rect = canvas.getBoundingClientRect();
    return renderer.cellAt(e.clientX - rect.left, e.clientY - rect.top);
  }

  const wantsMouse = (e) => renderer.modes & MODE_MOUSE && !e.shiftKey;
  const sameCell = (a, b) => a && b && a.col === b.col && a.row === b.row;

  /**
   * Ctrl+hover underlines the link under the pointer and shows its real URI as a tooltip, since
   * OSC 8 text can differ from where the link goes.
   */
  function refreshLinkHover() {
    const link = pointer?.ctrl ? renderer.linkAt(pointer.cell.row, pointer.cell.col) : null;
    renderer.setHover(pointer?.cell.row ?? 0, link);
    hoverUri = link?.uri ?? null;
  }

  function trackPointer(e, cell = pointer?.cell) {
    if (!renderer || !cell) return;
    pointer = { cell, ctrl: e.ctrlKey };
    refreshLinkHover();
  }

  function onCtrlKey(e) {
    if (e.key === "Control" && pointer) trackPointer(e);
  }

  function clearLinkHover() {
    pointer = null;
    if (renderer) refreshLinkHover();
  }

  function openLink(uri) {
    const target = linkTarget(uri);
    if (!target) return onNotice(t("No se puede abrir este enlace: {uri}", { uri }));
    if (target.kind === "file") return onOpenFile(target.path);
    followLink(target.url).catch((err) => onNotice(String(err)));
  }

  function onMouseDown(e) {
    onFocusRequest();
    focusInput();
    e.preventDefault();
    const cell = cellFromEvent(e);
    const link = e.ctrlKey && e.button === 0 ? renderer.linkAt(cell.row, cell.col) : null;
    if (link) return openLink(link.uri);
    if (wantsMouse(e)) {
      mouseDragging = true;
      dragButton = e.button;
      lastMouseCell = cell;
      return send(encodeMouse({ kind: "press", button: e.button, ...cell, alt: e.altKey, ctrl: e.ctrlKey }, renderer.modes));
    }
    if (e.button !== 0) return;
    const action = e.detail >= 3 ? "line" : e.detail === 2 ? "word" : "simple";
    selecting = true;
    selectionMoved = action !== "simple";
    invoke("term_select", { host: remoteHost, id, action, ...cell });
  }

  function onMouseMove(e) {
    if (!renderer) return;
    const cell = cellFromEvent(e);
    trackPointer(e, cell);
    if (!selecting && !mouseDragging) return reportMotion(e, cell);
    if (sameCell(cell, lastMouseCell)) return;
    lastMouseCell = cell;
    if (mouseDragging) {
      if (!(renderer.modes & (MODE_MOUSE_DRAG | MODE_MOUSE_MOTION))) return;
      return send(encodeMouse({ kind: "drag", button: dragButton, ...cell }, renderer.modes));
    }
    selectionMoved = true;
    invoke("term_select", { host: remoteHost, id, action: "update", ...cell });
  }

  /** Any-event tracking (1003): apps such as Claude Code highlight what the pointer is over. */
  function reportMotion(e, cell) {
    if (!(renderer.modes & MODE_MOUSE_MOTION) || e.shiftKey || sameCell(cell, lastMotionCell)) return;
    lastMotionCell = cell;
    send(encodeMouse({ kind: "move", button: 0, ...cell, alt: e.altKey, ctrl: e.ctrlKey }, renderer.modes));
  }

  // Listens on window so a button released outside the terminal still ends the drag or selection.
  function onMouseUp(e) {
    if (!mouseDragging && !selecting) return;
    if (mouseDragging && e.button !== dragButton) return;
    if (mouseDragging) {
      mouseDragging = false;
      send(encodeMouse({ kind: "release", button: e.button, ...cellFromEvent(e) }, renderer.modes));
    }
    if (selecting && !selectionMoved) invoke("term_select", { host: remoteHost, id, action: "clear", col: 0, row: 0 });
    selecting = false;
    lastMouseCell = null;
  }

  function onWheel(e) {
    e.preventDefault();
    scrollPixels(e.deltaMode === 1 ? e.deltaY * renderer.cellHeight : e.deltaY, e);
  }

  function onPointerDown(e) {
    if (touch && e.pointerType === "touch") fingers.start(e.pointerId, e.clientY);
  }

  function onPointerMove(e) {
    if (!touch || e.pointerType !== "touch") return;
    const pixels = fingers.move(e.pointerId, e.clientY);
    if (pixels) scrollPixels(pixels, e);
  }

  function scrollPixels(pixels, e) {
    if (!renderer || id === null) return;
    wheelAccumulator += pixels;
    const lines = Math.trunc(wheelAccumulator / renderer.cellHeight);
    if (!lines) return;
    wheelAccumulator -= lines * renderer.cellHeight;
    const steps = Math.min(Math.abs(lines), 10);
    if (wantsMouse(e)) {
      const button = lines < 0 ? WHEEL_UP : WHEEL_DOWN;
      const report = encodeMouse({ kind: "press", button, ...cellFromEvent(e) }, renderer.modes);
      return send(report?.repeat(steps));
    }
    if (renderer.modes & MODE_ALT_SCREEN) {
      const arrow = renderer.modes & MODE_APP_CURSOR ? (lines < 0 ? "\x1bOA" : "\x1bOB") : lines < 0 ? "\x1b[A" : "\x1b[B";
      restartLive();
      return send(arrow.repeat(steps));
    }
    invoke("term_scroll", { host: remoteHost, id, lines: -lines });
  }

  function onFocusChange(focused) {
    renderer?.setFocused(focused);
    if (renderer && renderer.modes & MODE_FOCUS_EVENTS) send(focused ? "\x1b[I" : "\x1b[O");
    // Another client may own the PTY size (D40): re-announce ours so the first keystroke restores it.
    if (focused) handleResize(true);
  }

  async function restart() {
    const old = id;
    id = null;
    status = "connecting";
    sessionId = null;
    if (old !== null) await invoke("term_kill", { host: remoteHost, id: old });
    connect();
  }

  async function close() {
    if (id !== null) await invoke("term_kill", { host: remoteHost, id });
    id = null;
    onClosed();
  }

  let benchFirstFrame = true;
  let benchOwner = false;
  let benchExpectFound = false;
  async function afterFrame() {
    frameWaiter?.();
    frameWaiter = null;
    const bench = await benchConfig();
    if (!bench.enabled) return;
    if (benchFirstFrame) {
      benchFirstFrame = false;
      if (benchClaimed) return;
      benchClaimed = true;
      benchOwner = true;
      mark("terminal-ready");
      if (bench.command) setTimeout(() => send(bench.command + "\r"), 300);
      if (bench.latency_samples) setTimeout(() => measureLatency(bench.latency_samples), 800);
    }
    if (!benchOwner) return;
    if (bench.expect && !benchExpectFound && renderer.text().includes(bench.expect)) {
      benchExpectFound = true;
      mark("expect-found");
    }
  }

  const nextFrame = () => new Promise((resolve) => (frameWaiter = resolve));

  async function measureLatency(samples) {
    const results = [];
    for (let i = 0; i < samples; i++) {
      const frame = nextFrame();
      const start = performance.now();
      send("x");
      await frame;
      results.push(performance.now() - start);
      const erased = nextFrame();
      send("\x7f");
      await erased;
    }
    mark(`latency-p95 ${percentile(results, 95).toFixed(1)}`);
  }

  // Derived props only notify on real changes, so unrelated workspace updates never steal focus.
  const isFocused = $derived(focused);
  const focusRequest = $derived(focusTick);

  // The device can become a touch one later (a mouse unplugged): the field must match `live` first,
  // or the difference would be sent as erases.
  $effect(() => {
    if (touch) untrack(restartLive);
    else if (input) input.value = "";
  });

  $effect(() => {
    void focusRequest;
    // On a phone the focus opens the keyboard: only a tap on the terminal asks for it. With the
    // keyboard already writing to another terminal, it follows the focused one.
    if (touch && !document.activeElement?.matches("[data-terminal-input]")) return;
    if (isFocused && input && document.activeElement !== input) untrack(() => input.focus({ preventScroll: true }));
  });

  /** Theme palette with this panel's zoom applied to the font size. */
  function palette() {
    const base = terminalPalette();
    return { ...base, fontSize: Math.round(base.fontSize * zoom * 10) / 10 };
  }

  let appliedThemeTick = themeTick;
  let appliedZoom = untrack(() => zoom);
  $effect(() => {
    if ((themeTick === appliedThemeTick && zoom === appliedZoom) || !renderer) return;
    appliedThemeTick = themeTick;
    appliedZoom = zoom;
    renderer.setPalette(palette());
    forceFull = true;
    handleResize();
    schedulePull();
  });

  onMount(() => {
    renderer = new TerminalRenderer(canvas, palette());
    renderer.setFocused(document.activeElement === input);
    const observer = new ResizeObserver(() => handleResize());
    observer.observe(host);
    window.addEventListener("mouseup", onMouseUp);
    window.addEventListener("keydown", onCtrlKey);
    window.addEventListener("keyup", onCtrlKey);
    document.fonts?.ready.then(() => {
      renderer.setPalette(palette());
      connect();
    });
    // Restored before its SSH host finished connecting: attach once it does.
    const stopSsh = onSshConnected(remoteHost, () => {
      if (id !== null || disposed) return;
      errorText = "";
      status = "connecting";
      connect();
    });
    return () => {
      disposed = true;
      stopSsh();
      observer.disconnect();
      clearTimeout(pullTimer);
      clearTimeout(resizeTimer);
      window.removeEventListener("mouseup", onMouseUp);
      window.removeEventListener("keydown", onCtrlKey);
      window.removeEventListener("keyup", onCtrlKey);
      if (id !== null) invoke("term_detach", { host: remoteHost, id });
    };
  });
</script>

<div class="shell">
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="term"
  class:touch
  class:link={hoverUri}
  class:dropping
  title={hoverUri ?? undefined}
  bind:this={host}
  onmousedown={onMouseDown}
  onmousemove={onMouseMove}
  onmouseleave={() => { clearLinkHover(); lastMotionCell = null; }}
  onwheel={onWheel}
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={() => fingers.end()}
  onpointercancel={() => fingers.end()}
  ondragover={onDragOver}
  ondragleave={() => (dropping = false)}
  ondrop={onDrop}
>
  <canvas bind:this={canvas}></canvas>
  {#if canUpload}<input class="files" type="file" multiple bind:this={fileInput} onchange={() => { handFiles([...fileInput.files]); fileInput.value = ""; }} />{/if}
  <textarea
    bind:this={input}
    class="input"
    data-terminal-input
    autocapitalize="off"
    autocomplete="off"
    autocorrect="off"
    spellcheck="false"
    aria-label="Terminal"
    onkeydown={onKeyDown}
    oninput={onInput}
    onpaste={onPaste}
    oncompositionend={onCompositionEnd}
    onfocus={() => onFocusChange(true)}
    onblur={() => onFocusChange(false)}
  ></textarea>

  {#if agent && agent.state !== "idle"}
    <div class="agent {agent.state}" class:shifted={passthrough && focused}>
      <span class="dot"></span>{agent.agent} · {{ working: t("trabajando"), waiting: t("esperando"), done: t("terminó") }[agent.state]}
    </div>
  {/if}

  {#if passthrough && focused}
    <div class="badge" onmousedown={(e) => { e.preventDefault(); e.stopPropagation(); }}>
      <span>PASSTHROUGH</span>
      <button
        type="button"
        class="badge-close"
        aria-label={t("Desactivar passthrough")}
        title={t("Desactivar passthrough")}
        onclick={() => onExitPassthrough()}
      ><Icon name="close" size={10} /></button>
    </div>
  {/if}

  {#if scrollOffset > 0}
    <button class="pill" onmousedown={(e) => e.stopPropagation()} onclick={scrollToBottom}><Icon name="down" size={12} /> {t("{n} líneas arriba", { n: scrollOffset })}</button>
  {/if}

  {#if status === "exited"}
    <div class="banner">{t("Proceso terminado")}{exitCode !== null ? ` ${t("(código {code})", { code: exitCode })}` : ""} · <kbd>Enter</kbd> {t("reiniciar")} · <kbd>Esc</kbd> {t("cerrar")}</div>
  {:else if status === "disconnected"}
    <div class="banner warn">{t("Reconectando con capyd…")}</div>
  {:else if status === "gone" && savedRecovery}
    {@const short = shortConversationId(savedRecovery.conversation_id)}
    <div class="banner recovery" onmousedown={(e) => e.stopPropagation()}>
      <span>
        {t("Sesión de {agent} guardada", { agent: savedRecovery.agent })}
        {#if short}<span class="rec-id">({short})</span>{/if}
      </span>
      <span class="rec-actions">
        <button class="rec-primary" onclick={() => recoverSession(true)}>{t("Retomar {agent}", { agent: savedRecovery.agent })} <kbd>Enter</kbd></button>
        <button class="rec-secondary" onclick={() => recoverSession(false)}>{t("Nueva shell")}</button>
      </span>
    </div>
  {:else if status === "gone"}
    <div class="banner warn">{t("La sesión ya no existe")} · <kbd>Enter</kbd> {t("nueva terminal")}</div>
  {:else if status === "error"}
    <div class="banner warn">{errorText}</div>
  {/if}

  {#if pendingPaste !== null}
    <div class="confirm" onmousedown={(e) => e.stopPropagation()}>
      <p>{t("¿Pegar {n} líneas? La shell no soporta pegado seguro y podría ejecutarlas.", { n: pendingPaste.split("\n").length })}</p>
      <div class="actions">
        <button class="danger" onclick={() => confirmPaste(true)}>{t("Pegar")}</button>
        <button onclick={() => confirmPaste(false)}>{t("Cancelar")}</button>
      </div>
    </div>
  {/if}
</div>
{#if touch && focused}
  <TouchKeys {armed} onKey={pressTouchKey} onArm={toggleModifier} onPaste={touchPaste} />
{/if}
</div>

<style>
  .shell { display: flex; flex-direction: column; width: 100%; height: 100%; }
  .term { position: relative; flex: 1; min-height: 0; width: 100%; overflow: hidden; background: var(--term-bg); padding: 4px 6px; cursor: text; }
  .term.touch { touch-action: none; }
  .term.link { cursor: pointer; }
  canvas { display: block; }
  .files { display: none; }
  .term.dropping { outline: 2px dashed var(--accent); outline-offset: -4px; }
  .input { position: absolute; left: -10000px; top: 0; width: 1px; height: 1px; opacity: 0; border: 0; padding: 0; resize: none; caret-color: transparent; pointer-events: none; }
  .agent { position: absolute; right: 8px; top: 6px; display: flex; align-items: center; gap: 5px; font-size: 10px; padding: 1px 7px; border-radius: 9px; background: color-mix(in srgb, var(--bg-elevated) 85%, transparent); border: 1px solid var(--border); color: var(--fg-muted); pointer-events: none; z-index: 2; }
  .agent.shifted { top: 26px; }
  .agent .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--accent); }
  .agent.working .dot { animation: agent-pulse 1.2s ease-in-out infinite; }
  .agent.waiting { color: var(--warning); border-color: var(--warning); }
  .agent.waiting .dot { background: var(--warning); }
  .agent.done .dot { background: var(--success, #73c991); }
  @keyframes agent-pulse { 50% { opacity: 0.3; } }
  .badge { position: absolute; right: 8px; top: 6px; z-index: 2; display: inline-flex; align-items: center; gap: 4px; font-size: 10px; letter-spacing: 0.05em; padding: 1px 3px 1px 6px; border-radius: 3px; background: var(--warning); color: #000; }
  .badge-close { display: inline-flex; align-items: center; justify-content: center; width: 14px; height: 14px; padding: 0; border: 0; border-radius: 2px; background: transparent; color: inherit; cursor: pointer; opacity: 0.7; transition: background var(--ease), opacity var(--ease); }
  .badge-close:hover { background: rgb(0 0 0 / 0.14); opacity: 1; }
  .badge-close:focus-visible { outline: 1px solid #000; outline-offset: 1px; }
  .pill { position: absolute; right: 12px; bottom: 10px; display: inline-flex; align-items: center; gap: 4px; background: var(--bg-elevated); border: 1px solid var(--border); border-radius: 12px; padding: 2px 10px; color: var(--fg); cursor: pointer; }
  .banner { position: absolute; left: 0; right: 0; bottom: 0; padding: 4px 10px; background: var(--bg-elevated); border-top: 1px solid var(--border); color: var(--fg-muted); }
  .banner.recovery { display: flex; align-items: center; justify-content: space-between; gap: var(--gap); flex-wrap: wrap; color: var(--fg); }
  .rec-id { font-family: var(--font-mono); font-variant-numeric: tabular-nums; color: var(--fg-muted); margin-left: 4px; }
  .rec-actions { display: flex; align-items: center; gap: var(--gap); }
  .rec-primary, .rec-secondary { height: 22px; padding: 0 8px; border-radius: var(--radius-ctl); border: 1px solid var(--line); font: inherit; font-size: 11px; cursor: pointer; transition: background var(--ease), color var(--ease), filter var(--ease); }
  .rec-primary { background: var(--accent); border-color: var(--accent); color: var(--accent-fg); }
  .rec-primary:hover { filter: brightness(1.1); }
  .rec-primary:focus-visible, .rec-secondary:focus-visible { outline: 1px solid var(--accent); outline-offset: 2px; }
  .rec-secondary { background: var(--bg-raised); color: var(--fg-muted); }
  .rec-secondary:hover { background: var(--bg-hover); color: var(--fg); }
  .banner.warn { color: var(--warning); }
  kbd { font-family: var(--font-mono); font-size: 11px; padding: 0 4px; border: 1px solid var(--border); border-radius: 3px; }
  .confirm { position: absolute; left: 50%; top: 30%; transform: translateX(-50%); width: min(420px, 90%); background: var(--bg-elevated); border: 1px solid var(--danger); border-radius: 6px; padding: 12px 14px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.4); cursor: default; }
  .confirm p { margin: 0 0 10px; }
  .actions { display: flex; gap: 8px; justify-content: flex-end; }
  .actions button { background: var(--bg-active); border: 1px solid var(--border); border-radius: 4px; padding: 3px 12px; cursor: pointer; }
  .actions .danger { background: var(--danger); border-color: var(--danger); color: #fff; }
</style>
