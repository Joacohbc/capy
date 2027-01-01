<script>
  import { hasFeature } from "@/lib/platform.js";
  import { onDestroy, onMount, untrack } from "svelte";
  import { benchConfig, mark } from "@/lib/bench.js";
  import { invoke } from "@/lib/ipc.js";
  import { listen } from "@/lib/ipc.js";
  import { dropBackup, onFlush, saveBackup } from "@/editor/backups.js";
  import { basicSetup } from "codemirror";
  import { EditorSelection, EditorState } from "@codemirror/state";
  import { EditorView, keymap } from "@codemirror/view";
  import { indentWithTab } from "@codemirror/commands";
  import { gotoLine } from "@codemirror/search";
  import { indentUnit } from "@codemirror/language";
  import { cmTheme, languageFor } from "@/editor/cm.js";
  import { bracketColors, gitChanges, indentColors, sameGitBase, setGitBase, showLines, shownLines } from "@/editor/decorations.js";
  import { webLinks } from "@/editor/webLinks.js";
  import { openLink } from "@/lib/links.js";
  import { compartments, fileName, parkState, stateCache } from "@/editor/session.js";
  import { createScrollTopTracker } from "@/viewers/scrollAnchor.js";
  import { iconUrl, loadIcons } from "@/icons/icons.js";
  import { t } from "@/lib/i18n.js";
  import { prefersJsonViewer } from "@/viewers/json.js";
  import { editorBanner, externalChangeAction, throttle } from "@/lib/freshness.js";

  const BACKUP_DEBOUNCE_MS = 1000;
  const VIEW_STATE_DEBOUNCE_MS = 2000;

  /** A highlighted part with more lines than this starts at the top of the view. */
  const LONG_PART = 20;

  let {
    panelId,
    path,
    remoteHost = null,
    viewState = null,
    goto = null,
    focused = false,
    focusTick = 0,
    themeTick = 0,
    tokenColors = [],
    settings,
    gitStatus = null,
    relativePath = path,
    onDirty = () => {},
    onViewState = () => {},
    onFocusRequest = () => {},
    onOpenInTerminal = () => {},
    onCompare = null,
    onPreview = null,
    onPreferViewer = null,
    wrap = null,
    zoom = 1,
    onOpenViewer = null,
    onOpenExternal = () => {},
    onNotice = () => {},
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
  let reloadFailed = $state(false);
  const banner = $derived(editorBanner({ externalChange, reloadFailed, dirty }));
  let conflict = $state(null);
  let saveError = $state(null);
  let iconSrc = $state(null);
  let version = null;
  // Disk hash the user chose to keep their unsaved changes over ("Mantener los míos").
  let dismissed = null;
  let diskHash = null;
  let savedDoc = null;
  let backupTimer = null;
  let viewTimer = null;
  // scrollTop seen on the last scroll: in onDestroy the DOM is already detached and reads 0.
  let scrollTracker = null;
  let dirtyTimer = null;

  const { panel: panelConf, language: languageConf, theme: themeConf, options: optionsConf, readOnly: readOnlyConf, vim: vimConf } = compartments;

  const isFocused = $derived(focused);
  const focusRequest = $derived(focusTick);
  const themeRequest = $derived(themeTick);

  function setDirty(value) {
    if (value === dirty) return;
    dirty = value;
    onDirty(value);
  }

  function editorTheme() {
    return cmTheme(meta.highlight, tokenColors);
  }

  function options() {
    const tabSize = settings["editor.tabSize"];
    return [
      EditorState.tabSize.of(tabSize),
      indentUnit.of(" ".repeat(tabSize)),
      (wrap ?? settings["editor.wordWrap"]) ? EditorView.lineWrapping : [],
      gitChanges(meta.highlight && settings["editor.gitGutter"]),
      meta.highlight && settings["editor.bracketColors"] ? bracketColors() : [],
      meta.highlight && settings["editor.indentColors"] ? indentColors() : [],
    ];
  }

  let gitSeq = 0;
  let gitKey = null;

  /** Path relative to the repo root, or null when the file is outside it or the gutter is off. */
  function gitRelative() {
    const root = gitStatus?.root;
    if (!settings["editor.gitGutter"] || !meta.highlight || !root || !path.startsWith(`${root}/`)) return null;
    return path.slice(root.length + 1);
  }

  /** Index contents of this file, or null when it is untracked, binary, outside the repo or the gutter is off. */
  async function fetchGitBase(rel) {
    if (rel == null) return null;
    const diff = await invoke("git_diff", { root: gitStatus.root, path: rel, orig: null, staged: false, host: remoteHost }).catch(() => null);
    if (!diff || diff.binary || (!diff.original && !diff.hunks.length)) return null;
    return diff.original;
  }

  /** Reloads the index base, skipping refreshes where this file's git state did not change. */
  async function refreshGitBase() {
    const rel = gitRelative();
    const entry = rel == null ? null : gitStatus.entries.find((e) => e.path === rel);
    const key = rel == null ? null : `${gitStatus.root}|${remoteHost}|${gitStatus.branch}|${entry ? `${entry.x}${entry.y}` : "clean"}`;
    if (key !== null && key === gitKey) return;
    gitKey = key;
    const seq = ++gitSeq;
    const base = await fetchGitBase(rel);
    if (seq !== gitSeq || !view || sameGitBase(view.state, base)) return;
    view.dispatch({ effects: setGitBase.of(base) });
  }

  $effect(() => {
    void gitStatus;
    void settings["editor.gitGutter"];
    if (status === "ready") untrack(refreshGitBase);
  });

  const wrapRequest = $derived(wrap);
  $effect(() => {
    void wrapRequest;
    untrack(() => view?.dispatch({ effects: optionsConf.reconfigure(options()) }));
  });

  async function loadLanguage() {
    if (!meta.highlight) return;
    const found = await languageFor(path);
    if (!found || !view) return;
    language = found.name;
    view?.dispatch({ effects: languageConf.reconfigure(found.support) });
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

  /** Everything that calls this component, so a parked state can be bound to the new one. */
  function panelBindings() {
    return [
      keymap.of([
        indentWithTab,
        { key: "Mod-s", preventDefault: true, run: () => (save(false), true) },
        { key: "Ctrl-g", run: gotoLine },
      ]),
      EditorView.updateListener.of(onUpdate),
      EditorView.domEventHandlers({ focus: () => onFocusRequest(), mousedown: () => void onFocusRequest() }),
      webLinks(t("Ctrl + clic para abrir"), (url) => openLink(url).catch((e) => onNotice(String(e)))),
    ];
  }

  function extensions() {
    return [
      shownLines,
      vimConf.of([]),
      basicSetup,
      panelConf.of(panelBindings()),
      languageConf.of([]),
      themeConf.of(editorTheme()),
      optionsConf.of(options()),
      readOnlyConf.of(EditorState.readOnly.of(meta.readOnly)),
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
        dropBackup(panelId);
      }
    }, 300);
    clearTimeout(backupTimer);
    backupTimer = setTimeout(writeBackup, BACKUP_DEBOUNCE_MS);
  }

  function writeBackup() {
    backupTimer = null;
    if (!view || !dirty) return;
    const json = JSON.stringify({ path, text: view.state.doc.toString(), version });
    saveBackup(panelId, json);
  }

  function currentViewState() {
    if (!view) return viewState;
    const { anchor, head } = view.state.selection.main;
    return { anchor, head, scrollTop: Math.round(scrollTracker?.top ?? 0) };
  }

  function reportViewState() {
    if (view) onViewState(currentViewState());
  }

  function createView(state, restore, scrollTop = restore?.scrollTop ?? 0) {
    view = new EditorView({ state, parent: host });
    scrollTracker = createScrollTopTracker(view.scrollDOM, scrollTop);
    // A line to go to wins over the position the file had.
    if (scrollTop && !goto) requestAnimationFrame(() => view && (view.scrollDOM.scrollTop = scrollTop));
    if (restore) {
      const len = state.doc.length;
      const anchor = Math.min(restore.anchor ?? 0, len);
      const head = Math.min(restore.head ?? anchor, len);
      view.dispatch({ selection: EditorSelection.single(anchor, head), effects: EditorView.scrollIntoView(head, { y: "center" }) });
    }
    status = "ready";
    if (isFocused) view.focus();
    benchConfig().then((c) => c.enabled && mark("editor-ready"));
  }

  async function open() {
    const parked = stateCache.take(panelId);
    if (parked) {
      version = parked.version;
      savedDoc = parked.savedDoc;
      meta = parked.meta;
      dirty = parked.dirty;
      language = parked.language;
      dismissed = parked.dismissed ?? null;
      const effects = [panelConf.reconfigure(panelBindings()), themeConf.reconfigure(editorTheme()), optionsConf.reconfigure(options())];
      createView(parked.state.update({ effects }).state, null, parked.scrollTop ?? viewState?.scrollTop ?? 0);
      loadVim();
      if (goto) gotoPosition(goto.line, goto.col, { focus: isFocused, end: goto.end });
      // Watcher events are missed while the panel is unmounted (and other Spaces are not watched).
      verify();
      return;
    }
    const [backupText, file] = await Promise.all([
      invoke("backup_read", { key: panelId }).catch(() => null),
      invoke("file_read", { path, host: remoteHost }).then((f) => ({ ok: f }), (e) => ({ err: e })),
    ]);
    const backup = backupText ? JSON.parse(backupText) : null;
    if (file.err && !(backup && file.err.kind === "not_found")) {
      error = file.err;
      status = "error";
      return;
    }
    const disk = file.ok;
    if (onPreferViewer && !goto && disk && !backup && prefersJsonViewer(path, disk.text, disk.size)) {
      onPreferViewer();
      return;
    }
    meta = disk ? { readOnly: disk.read_only, highlight: disk.highlight, lossy: disk.lossy, size: disk.size } : { readOnly: false, highlight: true, lossy: false, size: 0 };
    version = backup?.version ?? disk?.version ?? null;
    const text = backup && backup.path === path ? backup.text : disk.text;
    const diskDoc = disk ? EditorState.create({ doc: disk.text }).doc : null;
    const state = EditorState.create({ doc: text, extensions: extensions() });
    savedDoc = diskDoc;
    const isDirty = !diskDoc || !state.doc.eq(diskDoc);
    dirty = isDirty;
    onDirty(isDirty);
    if (!isDirty && backup) dropBackup(panelId);
    if (backup && disk && backup.version?.hash !== disk.version.hash) {
      diskHash = disk.version.hash;
      externalChange = true;
    }
    createView(state, viewState);
    if (goto) gotoPosition(goto.line, goto.col, { focus: isFocused, end: goto.end });
    loadLanguage();
    loadVim();
  }

  async function save(force) {
    if (!view) return;
    if (meta.readOnly) {
      // Restored changes to a file that is no longer writable: say why Ctrl+S does nothing.
      if (dirty) saveError = t("el archivo es de solo lectura");
      return;
    }
    const text = view.state.doc.toString();
    try {
      const outcome = await invoke("file_write", { path, text, expected: version, force, host: remoteHost });
      if (outcome.kind === "conflict") {
        conflict = { current: outcome.current };
        saveError = null;
        return;
      }
      version = outcome.version;
      savedDoc = view.state.doc;
      externalChange = false;
      reloadFailed = false;
      dismissed = null;
      conflict = null;
      saveError = null;
      setDirty(false);
      dropBackup(panelId);
    } catch (e) {
      conflict = null;
      saveError = String(e?.message ?? e);
    }
  }

  /** Replaces the buffer with the disk. `auto` (a clean buffer following the disk) backs off if
   *  the user starts typing while the file is read, so unsaved changes are never overwritten. */
  async function reload(auto = false) {
    conflict = null;
    saveError = null;
    externalChange = false;
    reloadFailed = false;
    dismissed = null;
    try {
      const disk = await invoke("file_read", { path, host: remoteHost });
      if (auto && dirty) {
        diskHash = disk.version.hash;
        externalChange = true;
        return;
      }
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
      dropBackup(panelId);
    } catch {
      // Keep the buffer on screen; the banner says it is outdated and offers to retry.
      if (view) reloadFailed = true;
    }
  }

  /** Compares the buffer's version with the disk and reloads or warns (lib/freshness.js). */
  async function verify() {
    if (!view) return;
    const current = await invoke("file_version", { path, host: remoteHost }).catch(() => null);
    if (!view) return;
    const action = externalChangeAction({ known: version, disk: current, dirty, dismissed });
    if (action === "reload") reload(true);
    else if (action === "conflict") {
      diskHash = current.hash;
      reloadFailed = false;
      externalChange = true;
    }
  }

  const recheck = throttle(verify);

  function onFileChanged(event) {
    if (event.payload === path) verify();
  }

  function keepMine() {
    dismissed = diskHash;
    externalChange = false;
    reloadFailed = false;
  }

  /** Moves the cursor to a 1-based line and column and centers it; with `end`, highlights up to that line. */
  export function gotoPosition(line, col = 1, { focus = true, end = null } = {}) {
    if (!view) return;
    const doc = view.state.doc;
    const target = doc.line(Math.max(1, Math.min(doc.lines, line)));
    const pos = Math.min(target.to, target.from + Math.max(0, col - 1));
    view.dispatch({ selection: EditorSelection.single(pos), effects: [EditorView.scrollIntoView(pos, end - line > LONG_PART ? { y: "start", yMargin: 60 } : { y: "center" }), ...(end ? [showLines.of({ from: line, to: end })] : [])] });
    if (focus) view.focus();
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
    dropBackup(panelId);
  }

  $effect(() => {
    void focusRequest;
    // Untracked here and in the other panels: what the focus handlers read would bring the focus back later.
    if (isFocused && view && !view.hasFocus) untrack(() => view.focus());
  });

  $effect(() => {
    if (isFocused) untrack(recheck);
  });

  let appliedSettings = untrack(() => settings);
  $effect(() => {
    if (settings === appliedSettings) return;
    appliedSettings = settings;
    untrack(() => view?.dispatch({ effects: optionsConf.reconfigure(options()) }));
  });

  let appliedTheme = untrack(() => themeTick);
  $effect(() => {
    if (themeRequest === appliedTheme) return;
    appliedTheme = themeRequest;
    view?.dispatch({ effects: [themeConf.reconfigure(editorTheme()), optionsConf.reconfigure(options())] });
    loadVim();
  });

  $effect(() => {
    void zoom;
    view?.requestMeasure();
  });

  $effect(() => {
    view?.dispatch({ effects: readOnlyConf.reconfigure(EditorState.readOnly.of(meta.readOnly)) });
  });

  const stopWatch = listen("file-changed", onFileChanged);
  const stopFlush = onFlush(() => {
    if (backupTimer === null) return;
    clearTimeout(backupTimer);
    writeBackup();
  });

  onMount(() => {
    loadIcons().then(() => (iconSrc = iconUrl(fileName(path))));
    open();
  });

  onDestroy(() => {
    stopWatch.then((un) => un());
    stopFlush();
    clearTimeout(viewTimer);
    clearTimeout(dirtyTimer);
    if (!view) return;
    if (dirty) {
      clearTimeout(backupTimer);
      writeBackup();
    }
    const viewNow = currentViewState();
    onViewState(viewNow);
    scrollTracker?.stop();
    parkState(panelId, { state: view.state, dirty, version, savedDoc, meta, language, dismissed, scrollTop: viewNow.scrollTop });
    view.destroy();
    view = null;
  });
</script>

<svelte:window onfocus={recheck} />

<div class="editor" style={zoom === 1 ? undefined : `--editor-font-size: ${Math.round(settings["editor.fontSize"] * zoom * 10) / 10}px`}>
  {#if banner === "external"}
    <div class="banner">
      <span>{t("El archivo cambió en disco y tienes cambios sin guardar.")}</span>
      <button onclick={() => reload()}>{t("Recargar (pierde tus cambios)")}</button>
      {#if onCompare}<button onclick={() => onCompare(path, view.state.doc.toString())}>{t("Comparar")}</button>{/if}
      <button onclick={keepMine}>{t("Mantener los míos")}</button>
    </div>
  {/if}
  {#if banner === "stale"}
    <div class="banner">
      <span>{t("El archivo cambió en disco: estás viendo una versión anterior.")}</span>
      <!-- auto: edits made since the banner appeared turn into the unsaved-changes banner. -->
      <button onclick={() => reload(true)}>{t("Refrescar")}</button>
    </div>
  {/if}
  {#if conflict}
    <div class="banner danger">
      <span>{t("No se guardó: el archivo cambió en disco desde que lo abriste.")}</span>
      <button class="primary" onclick={() => save(true)}>{t("Sobrescribir")}</button>
      <button onclick={() => reload()}>{t("Recargar")}</button>
      {#if onCompare}<button onclick={() => onCompare(path, view.state.doc.toString())}>{t("Comparar")}</button>{/if}
      <button onclick={() => (conflict = null)}>{t("Cancelar")}</button>
    </div>
  {/if}
  {#if saveError}
    <div class="banner danger">
      <span>{t("No se pudo guardar: {error}", { error: saveError })}</span>
      {#if !meta.readOnly}<button onclick={() => save(false)}>{t("Reintentar")}</button>{/if}
      <button onclick={() => (saveError = null)}>{t("Cerrar")}</button>
    </div>
  {/if}
  <div class="host" bind:this={host}></div>
  {#if status === "loading"}
    <div class="center">{t("Abriendo {name}…", { name: fileName(path) })}</div>
  {:else if status === "error"}
    <div class="center">
      {#if error?.kind === "not_found"}
        <p>{t("No existe {path}.", { path })}</p>
      {:else if error?.kind === "binary"}
        <p>{t("{name} es un archivo binario.", { name: fileName(path) })}</p>
        {#if onOpenViewer}<button onclick={onOpenViewer}>{t("Abrir en el visor")}</button>{/if}
        {#if hasFeature("desktopApps")}<button onclick={() => onOpenExternal(path)}>{t("Abrir con la aplicación del sistema")}</button>{/if}
      {:else if error?.kind === "too_large"}
        <p>{t("{name} pesa {size} MB: es demasiado grande para el editor.", { name: fileName(path), size: (error.size / 1048576).toFixed(0) })}</p>
        <button onclick={() => onOpenInTerminal(`less -- ${JSON.stringify(path)}`)}>{t("Abrir con less en una terminal")}</button>
      {:else}
        <p>{t("No se pudo abrir {path}: {error}", { path, error: error?.message ?? JSON.stringify(error) })}</p>
      {/if}
    </div>
  {/if}
  <footer class="status">
    {#if iconSrc}<img src={iconSrc} alt="" width="14" height="14" />{/if}
    <span class="path" title={path}>{relativePath}{dirty ? " ●" : ""}</span>
    {#if meta.readOnly}<span class="tag">{t("solo lectura")}</span>{/if}
    {#if meta.lossy}<span class="tag warn">{t("no es UTF-8")}</span>{/if}
    {#if !meta.highlight}<span class="tag">{t("sin resaltado (> 2 MB)")}</span>{/if}
    <span class="spacer"></span>
    {#if cursor.selected}<span>{t("{n} sel.", { n: cursor.selected })}</span>{/if}
    <span>Ln {cursor.line}, Col {cursor.col}</span>
    {#if language}<span>{language}</span>{/if}
    {#if onPreview}<button class="preview" title={t("Abrir la vista previa al lado")} onclick={onPreview}>{t("Vista previa")}</button>{/if}
    {#if settings["editor.vim"]}<span class="tag">VIM</span>{/if}
  </footer>
</div>

<style>
  .editor { position: relative; display: flex; flex-direction: column; width: 100%; height: 100%; background: var(--bg); }
  .host { flex: 1; min-height: 0; overflow: hidden; }
  .host :global(.cm-editor) { height: 100%; outline: none; }
  .center { position: absolute; inset: 0 0 24px 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; color: var(--fg-muted); background: var(--bg); text-align: center; padding: 16px; }
  .center button, .banner button { background: var(--bg-selected); border: 1px solid var(--border); border-radius: var(--radius-ctl); padding: 2px 10px; cursor: pointer; }
  .banner { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 4px 10px; background: color-mix(in srgb, var(--warning) 18%, var(--bg-panel)); border-bottom: 1px solid var(--warning); font-size: 12px; }
  .banner.danger { background: color-mix(in srgb, var(--danger) 18%, var(--bg-panel)); border-color: var(--danger); }
  .banner span { flex: 1; min-width: 200px; }
  .banner .primary { background: var(--danger); border-color: var(--danger); color: #fff; }
  .status { display: flex; align-items: center; gap: 10px; height: 22px; padding: 0 8px; font-size: 11px; color: var(--fg-muted); background: var(--bg-panel); border-top: 1px solid var(--border); flex-shrink: 0; white-space: nowrap; overflow: hidden; }
  .path { overflow: hidden; text-overflow: ellipsis; }
  .spacer { flex: 1; }
  .tag { padding: 0 5px; border-radius: var(--radius-ctl); background: var(--bg-selected); }
  .tag.warn { color: var(--warning); }
  .preview { background: none; border: 0; color: var(--fg-muted); cursor: pointer; font: inherit; font-size: 11px; padding: 0 4px; }
  .preview:hover { color: var(--fg); }
</style>
