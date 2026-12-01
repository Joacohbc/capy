<script>
  import { onDestroy, onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { basicSetup } from "codemirror";
  import { Compartment, EditorSelection, EditorState } from "@codemirror/state";
  import { EditorView, keymap } from "@codemirror/view";
  import { indentWithTab } from "@codemirror/commands";
  import { gotoLine } from "@codemirror/search";
  import { HighlightStyle, LanguageDescription, indentUnit, syntaxHighlighting } from "@codemirror/language";
  import { highlightSpecs } from "./highlight.js";
  import { fileName, parkState, stateCache } from "./session.js";
  import { iconUrl, loadIcons } from "../icons/icons.js";

  const BACKUP_DEBOUNCE_MS = 1000;
  const VIEW_STATE_DEBOUNCE_MS = 2000;

  let {
    panelId,
    path,
    viewState = null,
    goto = null,
    focused = false,
    focusTick = 0,
    themeTick = 0,
    tokenColors = [],
    settings,
    relativePath = path,
    onDirty = () => {},
    onViewState = () => {},
    onFocusRequest = () => {},
    onOpenInTerminal = () => {},
    onCompare = null,
  } = $props();

  let host;
  let view = null;
  let status = $state("loading");
  let error = $state(null);
  let dirty = $state(false);
  let meta = $state({ readOnly: false, highlight: true, lossy: false, size: 0 });
  let cursor = $state({ line: 1, col: 1, selected: 0 });
  let language = $state("");
  let externalChange = $state(false);
  let conflict = $state(null);
  let iconSrc = $state(null);
  let version = null;
  let savedDoc = null;
  let backupTimer = null;
  let viewTimer = null;
  let dirtyTimer = null;

  const languageConf = new Compartment();
  const themeConf = new Compartment();
  const optionsConf = new Compartment();
  const readOnlyConf = new Compartment();
  const vimConf = new Compartment();

  const isFocused = $derived(focused);
  const focusRequest = $derived(focusTick);
  const themeRequest = $derived(themeTick);

  function setDirty(value) {
    if (value === dirty) return;
    dirty = value;
    onDirty(value);
  }

  function editorTheme() {
    return [
      EditorView.theme({
        "&": { height: "100%", backgroundColor: "var(--bg)", color: "var(--fg)", fontSize: "var(--editor-font-size, 14px)" },
        ".cm-scroller": { fontFamily: "var(--font-editor, var(--font-mono))", lineHeight: "1.5" },
        ".cm-gutters": { backgroundColor: "var(--bg)", color: "var(--fg-muted)", border: "none" },
        ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--fg) 5%, transparent)" },
        ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--fg)" },
        ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--term-cursor)", borderLeftWidth: "2px" },
        "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": { backgroundColor: "var(--term-selection) !important" },
        ".cm-selectionMatch": { backgroundColor: "color-mix(in srgb, var(--term-selection) 50%, transparent)" },
        ".cm-panels": { backgroundColor: "var(--bg-panel)", color: "var(--fg)" },
        ".cm-panels input, .cm-panels button": { color: "var(--fg)" },
        ".cm-textfield": { backgroundColor: "var(--bg-input, var(--bg))", border: "1px solid var(--border)" },
        ".cm-button": { backgroundImage: "none", backgroundColor: "var(--bg-active)", border: "1px solid var(--border)" },
        ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, var(--warning) 35%, transparent)" },
        ".cm-searchMatch-selected": { backgroundColor: "color-mix(in srgb, var(--accent) 50%, transparent)" },
        ".cm-tooltip": { backgroundColor: "var(--bg-elevated)", border: "1px solid var(--border)" },
        ".cm-tooltip-autocomplete > ul > li[aria-selected]": { backgroundColor: "var(--bg-active)", color: "var(--fg)" },
        ".cm-foldPlaceholder": { backgroundColor: "var(--bg-active)", border: "none", color: "var(--fg-muted)" },
        ".cm-matchingBracket": { backgroundColor: "color-mix(in srgb, var(--accent) 30%, transparent)", outline: "none" },
      }, { dark: !document.documentElement.dataset.light }),
      meta.highlight ? syntaxHighlighting(HighlightStyle.define(highlightSpecs(tokenColors))) : [],
    ];
  }

  function options() {
    const tabSize = settings["editor.tabSize"];
    return [
      EditorState.tabSize.of(tabSize),
      indentUnit.of(" ".repeat(tabSize)),
      settings["editor.wordWrap"] ? EditorView.lineWrapping : [],
    ];
  }

  async function loadLanguage() {
    if (!meta.highlight) return;
    const { languages } = await import("@codemirror/language-data");
    const desc = LanguageDescription.matchFilename(languages, fileName(path));
    if (!desc || !view) return;
    language = desc.name;
    const support = await desc.load();
    view?.dispatch({ effects: languageConf.reconfigure(support) });
  }

  async function loadVim() {
    if (!view) return;
    if (!settings["editor.vim"]) {
      view.dispatch({ effects: vimConf.reconfigure([]) });
      return;
    }
    const { vim } = await import("@replit/codemirror-vim");
    view?.dispatch({ effects: vimConf.reconfigure(vim()) });
  }

  function extensions() {
    return [
      vimConf.of([]),
      basicSetup,
      keymap.of([
        indentWithTab,
        { key: "Mod-s", preventDefault: true, run: () => (save(false), true) },
        { key: "Ctrl-g", run: gotoLine },
      ]),
      languageConf.of([]),
      themeConf.of(editorTheme()),
      optionsConf.of(options()),
      readOnlyConf.of(EditorState.readOnly.of(meta.readOnly)),
      EditorView.updateListener.of(onUpdate),
      EditorView.domEventHandlers({ focus: () => onFocusRequest(), mousedown: () => onFocusRequest() }),
    ];
  }

  function onUpdate(update) {
    if (update.selectionSet || update.docChanged) {
      const head = update.state.selection.main.head;
      const line = update.state.doc.lineAt(head);
      cursor = { line: line.number, col: head - line.from + 1, selected: update.state.selection.ranges.reduce((n, r) => n + r.to - r.from, 0) };
      clearTimeout(viewTimer);
      viewTimer = setTimeout(reportViewState, VIEW_STATE_DEBOUNCE_MS);
    }
    if (!update.docChanged) return;
    setDirty(true);
    clearTimeout(dirtyTimer);
    dirtyTimer = setTimeout(() => {
      if (view && savedDoc && view.state.doc.eq(savedDoc)) {
        setDirty(false);
        invoke("backup_delete", { key: panelId });
      }
    }, 300);
    clearTimeout(backupTimer);
    backupTimer = setTimeout(writeBackup, BACKUP_DEBOUNCE_MS);
  }

  function writeBackup() {
    if (!view || !dirty) return;
    const json = JSON.stringify({ path, text: view.state.doc.toString(), version });
    invoke("backup_write", { key: panelId, json }).catch(() => {});
  }

  function currentViewState() {
    if (!view) return viewState;
    const { anchor, head } = view.state.selection.main;
    return { anchor, head, scrollTop: view.scrollDOM.scrollTop };
  }

  function reportViewState() {
    if (view) onViewState(currentViewState());
  }

  function createView(state, restore) {
    view = new EditorView({ state, parent: host });
    if (restore) {
      const len = state.doc.length;
      const anchor = Math.min(restore.anchor ?? 0, len);
      const head = Math.min(restore.head ?? anchor, len);
      view.dispatch({ selection: EditorSelection.single(anchor, head), effects: EditorView.scrollIntoView(head, { y: "center" }) });
      if (restore.scrollTop) requestAnimationFrame(() => view && (view.scrollDOM.scrollTop = restore.scrollTop));
    }
    status = "ready";
    if (isFocused) view.focus();
    invoke("bench_mark", { label: "editor-ready" });
  }

  async function open() {
    const parked = stateCache.take(panelId);
    if (parked) {
      version = parked.version;
      savedDoc = parked.savedDoc;
      meta = parked.meta;
      dirty = parked.dirty;
      language = parked.language;
      createView(parked.state, null);
      view.dispatch({ effects: [themeConf.reconfigure(editorTheme()), optionsConf.reconfigure(options())] });
      loadVim();
      return;
    }
    const [backupText, file] = await Promise.all([
      invoke("backup_read", { key: panelId }).catch(() => null),
      invoke("file_read", { path }).then((f) => ({ ok: f }), (e) => ({ err: e })),
    ]);
    const backup = backupText ? JSON.parse(backupText) : null;
    if (file.err && !(backup && file.err.kind === "not_found")) {
      error = file.err;
      status = "error";
      return;
    }
    const disk = file.ok;
    meta = disk ? { readOnly: disk.read_only, highlight: disk.highlight, lossy: disk.lossy, size: disk.size } : { readOnly: false, highlight: true, lossy: false, size: 0 };
    version = backup?.version ?? disk?.version ?? null;
    const text = backup && backup.path === path ? backup.text : disk.text;
    const diskDoc = disk ? EditorState.create({ doc: disk.text }).doc : null;
    const state = EditorState.create({ doc: text, extensions: extensions() });
    savedDoc = diskDoc;
    const isDirty = !diskDoc || !state.doc.eq(diskDoc);
    dirty = isDirty;
    onDirty(isDirty);
    if (!isDirty && backup) invoke("backup_delete", { key: panelId });
    if (backup && disk && backup.version?.hash !== disk.version.hash) externalChange = true;
    createView(state, viewState);
    if (goto) gotoPosition(goto.line, goto.col);
    loadLanguage();
    loadVim();
  }

  async function save(force) {
    if (!view || meta.readOnly) return;
    const text = view.state.doc.toString();
    try {
      const outcome = await invoke("file_write", { path, text, expected: version, force });
      if (outcome.kind === "conflict") {
        conflict = { current: outcome.current };
        return;
      }
      version = outcome.version;
      savedDoc = view.state.doc;
      externalChange = false;
      conflict = null;
      setDirty(false);
      invoke("backup_delete", { key: panelId });
    } catch (e) {
      error = { kind: "io", message: String(e) };
    }
  }

  async function reload() {
    conflict = null;
    externalChange = false;
    try {
      const disk = await invoke("file_read", { path });
      const { anchor, head } = view.state.selection.main;
      const len = disk.text.length;
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: disk.text },
        selection: EditorSelection.single(Math.min(anchor, len), Math.min(head, len)),
      });
      version = disk.version;
      savedDoc = view.state.doc;
      meta = { readOnly: disk.read_only, highlight: disk.highlight, lossy: disk.lossy, size: disk.size };
      setDirty(false);
      invoke("backup_delete", { key: panelId });
    } catch (e) {
      error = e;
      status = "error";
    }
  }

  async function onFileChanged(event) {
    if (event.payload !== path || !view) return;
    const current = await invoke("file_version", { path });
    if (!current || current.hash === version?.hash) return;
    if (dirty) externalChange = true;
    else reload();
  }

  /** Moves the cursor to a 1-based line and column and centers it. */
  export function gotoPosition(line, col = 1) {
    if (!view) return;
    const doc = view.state.doc;
    const target = doc.line(Math.max(1, Math.min(doc.lines, line)));
    const pos = Math.min(target.to, target.from + Math.max(0, col - 1));
    view.dispatch({ selection: EditorSelection.single(pos), effects: EditorView.scrollIntoView(pos, { y: "center" }) });
    view.focus();
  }

  export function isDirty() {
    return dirty;
  }

  export function saveNow() {
    return save(false);
  }

  /** Throws away unsaved changes and the hot-exit backup (used when closing without saving). */
  export function discard() {
    clearTimeout(backupTimer);
    dirty = false;
    invoke("backup_delete", { key: panelId });
  }

  $effect(() => {
    void focusRequest;
    if (isFocused && view && !view.hasFocus) view.focus();
  });

  let appliedTheme = untrack(() => themeTick);
  $effect(() => {
    if (themeRequest === appliedTheme) return;
    appliedTheme = themeRequest;
    view?.dispatch({ effects: [themeConf.reconfigure(editorTheme()), optionsConf.reconfigure(options())] });
    loadVim();
  });

  $effect(() => {
    view?.dispatch({ effects: readOnlyConf.reconfigure(EditorState.readOnly.of(meta.readOnly)) });
  });

  const stopWatch = listen("file-changed", onFileChanged);

  onMount(() => {
    loadIcons().then(() => (iconSrc = iconUrl(fileName(path))));
    open();
  });

  onDestroy(() => {
    stopWatch.then((un) => un());
    clearTimeout(viewTimer);
    clearTimeout(dirtyTimer);
    if (!view) return;
    if (dirty) {
      clearTimeout(backupTimer);
      writeBackup();
    }
    onViewState(currentViewState());
    parkState(panelId, { state: view.state, dirty, version, savedDoc, meta, language });
    view.destroy();
    view = null;
  });
</script>

<div class="editor">
  {#if externalChange}
    <div class="banner">
      <span>El archivo cambió en disco y tienes cambios sin guardar.</span>
      <button onclick={reload}>Recargar (pierde tus cambios)</button>
      {#if onCompare}<button onclick={() => onCompare(path, view.state.doc.toString())}>Comparar</button>{/if}
      <button onclick={() => (externalChange = false)}>Mantener los míos</button>
    </div>
  {/if}
  {#if conflict}
    <div class="banner danger">
      <span>No se guardó: el archivo cambió en disco desde que lo abriste.</span>
      <button class="primary" onclick={() => save(true)}>Sobrescribir</button>
      <button onclick={reload}>Recargar</button>
      {#if onCompare}<button onclick={() => onCompare(path, view.state.doc.toString())}>Comparar</button>{/if}
      <button onclick={() => (conflict = null)}>Cancelar</button>
    </div>
  {/if}
  <div class="host" bind:this={host}></div>
  {#if status === "loading"}
    <div class="center">Abriendo {fileName(path)}…</div>
  {:else if status === "error"}
    <div class="center">
      {#if error?.kind === "not_found"}
        <p>No existe {path}.</p>
      {:else if error?.kind === "binary"}
        <p>{fileName(path)} es un archivo binario.</p>
      {:else if error?.kind === "too_large"}
        <p>{fileName(path)} pesa {(error.size / 1048576).toFixed(0)} MB: es demasiado grande para el editor.</p>
        <button onclick={() => onOpenInTerminal(`less -- ${JSON.stringify(path)}`)}>Abrir con less en una terminal</button>
      {:else}
        <p>No se pudo abrir {path}: {error?.message ?? JSON.stringify(error)}</p>
      {/if}
    </div>
  {/if}
  <footer class="status">
    {#if iconSrc}<img src={iconSrc} alt="" width="14" height="14" />{/if}
    <span class="path" title={path}>{relativePath}{dirty ? " ●" : ""}</span>
    {#if meta.readOnly}<span class="tag">solo lectura</span>{/if}
    {#if meta.lossy}<span class="tag warn">no es UTF-8</span>{/if}
    {#if !meta.highlight}<span class="tag">sin resaltado (&gt; 2 MB)</span>{/if}
    <span class="spacer"></span>
    {#if cursor.selected}<span>{cursor.selected} sel.</span>{/if}
    <span>Ln {cursor.line}, Col {cursor.col}</span>
    {#if language}<span>{language}</span>{/if}
    {#if settings["editor.vim"]}<span class="tag">VIM</span>{/if}
  </footer>
</div>

<style>
  .editor { position: relative; display: flex; flex-direction: column; width: 100%; height: 100%; background: var(--bg); }
  .host { flex: 1; min-height: 0; overflow: hidden; }
  .host :global(.cm-editor) { height: 100%; outline: none; }
  .center { position: absolute; inset: 0 0 24px 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; color: var(--fg-muted); background: var(--bg); text-align: center; padding: 16px; }
  .center button, .banner button { background: var(--bg-active); border: 1px solid var(--border); border-radius: 4px; padding: 2px 10px; cursor: pointer; }
  .banner { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 4px 10px; background: color-mix(in srgb, var(--warning) 18%, var(--bg-panel)); border-bottom: 1px solid var(--warning); font-size: 12px; }
  .banner.danger { background: color-mix(in srgb, var(--danger) 18%, var(--bg-panel)); border-color: var(--danger); }
  .banner span { flex: 1; min-width: 200px; }
  .banner .primary { background: var(--danger); border-color: var(--danger); color: #fff; }
  .status { display: flex; align-items: center; gap: 10px; height: 22px; padding: 0 8px; font-size: 11px; color: var(--fg-muted); background: var(--bg-panel); border-top: 1px solid var(--border); flex-shrink: 0; white-space: nowrap; overflow: hidden; }
  .path { overflow: hidden; text-overflow: ellipsis; }
  .spacer { flex: 1; }
  .tag { padding: 0 5px; border-radius: 3px; background: var(--bg-active); }
  .tag.warn { color: var(--warning); }
</style>
