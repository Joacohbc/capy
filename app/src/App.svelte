<script>
  import { launchBrowser } from "@/browser/launch.js";
  import { linkFollower, panelOpener } from "@/browser/followLink.js";
  import { newTabIntent } from "@/layout/newTabIntent.js";
  import { onLink, openUrl } from "@/lib/links.js";
  import NoticeBell from "@/notices/NoticeBell.svelte";
  import { placeOf, readSeen, saveSeen, takeNoticeFromUrl, unseenNotices } from "@/notices/notices.js";
  import { isToldByPush, onNoticePressed } from "@/lib/push.js";
  import { restartPlan } from "@/lib/restart.js";
  import { hasFeature, uploadUrl } from "@/lib/platform.js";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { Channel, invoke, onConnection, onConnectionBack, onNotLinked } from "@/lib/ipc.js";
  import { listen } from "@/lib/ipc.js";
  import { getCurrentWindow } from "@/lib/window.js";
  import TerminalPanel from "@/terminal/TerminalPanel.svelte";
  import LayoutView from "@/layout/LayoutView.svelte";
  import PinnedBar from "@/layout/PinnedBar.svelte";
  import MovePanelMenu from "@/layout/MovePanelMenu.svelte";
  import { moveTargets } from "@/layout/moveTargets.js";
  import TabBar from "@/layout/TabBar.svelte";
  import StatusBar from "@/layout/StatusBar.svelte";
  import ResizeEdges from "@/layout/ResizeEdges.svelte";
  import { CommandRegistry } from "@/commands/registry.js";
  import { tableResizePanel } from "@/commands/tableResize.js";
  import { chordFromEvent, Keymap, parseKeysJson, BROWSER_RESERVED } from "@/keymap/keymap.js";
  import { FLOAT_BOX, autoDir, findPanel, neighbor, panel as makePanel, panels, replacePanel, resize, swap } from "@/layout/model.js";
  import * as W from "@/layout/workspace.js";
  import { adoptedWorkspace, hostedSpaces, layoutChanged, missingSpaces, reconcile, spaceJson } from "@/layout/space-sync.js";
  import PanelSwitcher from "@/layout/PanelSwitcher.svelte";
  import { DESKTOP_VIEW, watchViewport } from "@/lib/viewport.js";
  import { watchScreen } from "@/lib/screen.js";
  import { benchConfig, mark } from "@/lib/bench.js";
  import Palette from "@/palette/Palette.svelte";
  import { MAX_COMMAND_MRU, MAX_RECENT_RUNS, parseAliases, touch } from "@/palette/sources.js";
  import Sidebar from "@/layout/Sidebar.svelte";
  import ToolMenu from "@/layout/ToolMenu.svelte";
  import ListPanel from "@/layout/ListPanel.svelte";
  import NavSidebar from "@/layout/NavSidebar.svelte";
  import PluginSection from "@/plugins/PluginSection.svelte";
  import { loadPlugins, pluginMountKey, pluginPets, pluginSections, pluginSource, pluginStructures, pluginTilesets } from "@/plugins/host.js";
  import PetLayer from "@/pets/PetLayer.svelte";
  import { resizePets } from "@/pets/spec.js";
  import TileLayer from "@/pets/TileLayer.svelte";
  import { emptyHistory, record, redo, undo } from "@/pets/history.js";
  import { emptyWorld, eraseDrawn, foodSpots, liquidFloors, worldArea, migrateWorld, restSpots, scaleSpots, parseStructures, parseWorld, project, serializeStructures, serializeWorld, tileFloors } from "@/pets/world.js";
  import { handlePetRequest } from "@/pets/control.js";
  import { handleControl } from "@/control/handlers.js";
  import { memoryOf, spaceOfMemory } from "@/control/memory.js";
  import { entryOf } from "@/control/memoryView.js";
  import { pruneOwners, removeMarks } from "@/control/marks.js";
  import { boards, hearBoards } from "@/boards/boards.js";
  import { boardKey, boardTime, boardsOf, neighbours, showBoard } from "@/boards/history.js";
  import { hasOpenQuestion, questionOf, stillAsked, takesPatch } from "@/questions/questions.js";
  import { addPet, linkedEntry, linkPet, MAX_PETS, movePet, parsePets, removeLabels, removePet, renamePet, serializePets, typedName } from "@/pets/instances.js";
  import Icon from "@/lib/Icon.svelte";
  import PanelFrame from "@/layout/PanelFrame.svelte";
  import { panelIcon, tabIcon } from "@/layout/panelIcon.js";
  import PanelControls from "@/layout/PanelControls.svelte";
  import Explorer from "@/explorer/Explorer.svelte";
  import { loadIcons, setLightIcons } from "@/icons/icons.js";
  import { iconNames } from "@/layout/spaceBadge.js";
  import { applyThemeVars, themeToCss } from "@/lib/vscode-theme.js";
  import { applySettings, DEFAULT_SETTINGS, parseSettings, withBundledFonts } from "@/lib/settings.js";
  import { fileName, tabName, stateCache } from "@/editor/session.js";
  import ConnectionBar from "@/lib/ConnectionBar.svelte";
  import { dropBackup, saveWaiting } from "@/editor/backups.js";
  import Confirm from "@/lib/Confirm.svelte";
  import BrowserDialog from "@/browser/BrowserDialog.svelte";
  import { afterState, shownState } from "@/agents/reports.js";
  import { agentProfile, panelTitle, parseWebPanels, withoutWebPanel, withWebPanel } from "@/browser/webPanels.js";
  import { fileSource } from "@/palette/files.js";
  import { explorerRoot, folderPlace, relativeTo, skillsRoot } from "@/explorer/tree.js";
  import SearchView from "@/search/SearchView.svelte";
  import SkillsView from "@/skills/SkillsView.svelte";
  import BoardsView from "@/boards/BoardsView.svelte";
  import GitPanel from "@/git/GitPanel.svelte";
  import { compareLabel, createGitModel, fileDecorations, fileDiffState, dateTimeAgo, repoForDir, splitPath, sameDiffPanel, shownRepo, statusForFile, totalChangeCount } from "@/git/model.js";
  import { compareTexts } from "@/git/compare.js";
  import AgentsView from "@/agents/AgentsView.svelte";
  import { clearQuestion, conversationOf, conversations, orchestratorRoom, unreadForUser } from "@/chat/chat.js";
  import { createHistory, unseenCount } from "@/control/spaceEvents.js";
  import { binaryViewer, extensionOf, previewFor, viewerFor } from "@/viewers/kinds.js";
  import { launchCommand, launchMenu, launchPrograms, machineKey, recordAgentUse } from "@/agents/launch.js";
  import { agentIconUrl, closeAgentsPrompt, DEFAULT_AGENTS, mostUrgent, normalizeState, parseAgents, shouldNotify, toSpecs } from "@/agents/agents.js";
  import { explainReport } from "@/agents/explain.js";
  import SshConnectModal from "@/remote/SshConnectModal.svelte";
  import HandoffModal from "@/agents/HandoffModal.svelte";
  import WebServeModal from "@/lib/WebServeModal.svelte";
  import { writeText } from "@/lib/clipboard.js";
  import { enableBrowserNotifications, notifyBrowser } from "@/lib/notify.js";
  import { closeAllSummary, detachedAgents, detachedSessions, sessionName, stillDetached } from "@/terminal/sessions.js";
  import FolderPicker from "@/explorer/FolderPicker.svelte";
  import { spaceNameFor } from "@/explorer/tree.js";
  import AskpassModal from "@/remote/AskpassModal.svelte";
  import { recordRecentRemote, sessionKey } from "@/remote/remote.js";
  import { onSshStatus } from "@/remote/status.js";
  import { getLang, resolveLang, t, tn } from "@/lib/i18n.js";
  import { draftTokenToClear } from "@/notes/draftTokens.js";

  const SAVE_DEBOUNCE_MS = 400;
  const RESIZE_STEP = 0.05;
  const DIRECTIONS = ["left", "right", "up", "down"];
  const DIR_LABEL = { left: "izquierda", right: "derecha", up: "arriba", down: "abajo" };

  // The workspace is immutable (every change builds a new object), so no deep proxies.
  let ws = $state.raw(null);
  let home = $state("/");
  let testingBuild = $state(false);
  let titles = $state({});
  let resizeMode = $state(false);
  let passthrough = $state(false);
  let notice = $state("");
  // How the page is connected with capy-web: null if well.
  let connection = $state(null);
  /** Handoff of the focused terminal's agent to another Space (D44): `{ spaceId, host, cwd, agent, sessionId }`. */
  let handoff = $state(null);
  let webServeOpen = $state(false);
  let webServePhone = $state(false);
  // A dev port from the Ports section, exposed through the same dialog ({ port, bind, addr, name }).
  let exposeTarget = $state(null);
  // Whether this desktop's capy-web is running (lights the globe in the tab bar).
  let webServing = $state(false);
  // capy-web: the terminal that should open its file picker, and a counter so asking twice works.
  let attachRequest = $state({ panelId: null, n: 0 });
  const requestAttach = (panelId) => (attachRequest = { panelId, n: attachRequest.n + 1 });
  // In a browser tab the browser keeps some chords (Ctrl+W, Ctrl+T…): leave them unbound there.
  const reservedChords = () => (hasFeature("window") ? null : BROWSER_RESERVED);
  let keymap = new Keymap(undefined, [], reservedChords());
  let saveTimer;
  let mruCycling = false;
  let stopConfigWatch;
  let stopGitWatch;
  let palette = $state(null);
  /** The open «Mover a…» menu: `{ panelId, at: { right, top } }`. */
  let moveMenu = $state(null);
  const moves = $derived(moveMenu && space ? moveTargets(space, moveMenu.panelId) : []);
  // Its panel is gone, or another Space is in view.
  $effect(() => {
    if (moveMenu && !moves.length) moveMenu = null;
  });
  let paletteState = $state({ commandMru: [], recentRuns: [] });
  let aliases = $state([]);
  let focusTick = $state(0);
  let themeTick = $state(0);
  let settings = $state(parseSettings(null));
  let ui = $state({ mode: "normal", nav: { open: true, width: 240, sections: {} }, left: { open: true, width: 260, view: "explorer" }, right: { open: false, width: 300 } });
  let gitStatuses = $state.raw([]);
  /** The folders that `gitStatuses` answers for: of another one, it is not known yet if it has a repository. */
  let gitFolders = $state.raw([]);
  let gitScanning = $state(false);
  let gitSeq = 0;
  let gitTick = $state(0);
  let gitModels = $state({});
  let gitTimer = null;
  let agentStates = $state({});
  let lastNotified = {};
  let searchView = $state();
  let skillsView = $state();
  let boardsView = $state();
  let searchModel = $state({ query: "", include: "", exclude: "", caseSensitive: false, wholeWord: false, regex: false, files: [], collapsed: new Set(), summary: null, running: false, error: "" });
  let iconsReady = $state(false);
  let explorer = $state();
  let tabBar = $state();
  let themeLabel = $state(null);
  let tokenColors = $state([]);
  let dirtyPanels = $state({});
  /** Self-update (.docs/releases.md): null, { state: "available" | "installing" | "ready", version, protocolChanged }. */
  let update = $state(null);
  let appliedIcon;
  const UPDATE_FIRST_CHECK_MS = 15_000;
  const UPDATE_EVERY_MS = 6 * 60 * 60 * 1000;
  let editorRefs = {};
  let viewerRefs = {};
  let boardRefs = {};
  let confirmDialog = $state(null);
  let confirmQueue = [];
  /** The dialog to open a page: `{ url, place, panel }`, with `panel` to change an open one. */
  let browserDialog = $state(null);
  let sshConnectOpen = $state(false);
  let askpassRequest = $state(null);
  let recentRemotes = $state([]);
  let sshStatuses = $state({});
  let stopSshEvents;
  // CodeMirror is loaded on first use so startup only pays for the terminal UI.
  let editorModule = null;
  const loadEditor = () => (editorModule ??= import("@/editor/EditorPanel.svelte"));
  let diffModule = null;
  const loadDiff = () => (diffModule ??= import("@/git/DiffPanel.svelte"));
  let multiDiffModule = null;
  const loadMultiDiff = () => (multiDiffModule ??= import("@/git/MultiDiffPanel.svelte"));
  const FOLLOW_TERMINAL_POLL_MS = 2000;
  const VIEWER_KINDS = ["markdown", "image", "csv", "pdf", "html", "json"];
  const viewerModules = {};
  const loadViewer = (kind) => (viewerModules[kind] ??= {
    markdown: () => import("@/viewers/MarkdownViewer.svelte"),
    image: () => import("@/viewers/ImageViewer.svelte"),
    csv: () => import("@/viewers/CsvViewer.svelte"),
    pdf: () => import("@/viewers/PdfViewer.svelte"),
    html: () => import("@/viewers/HtmlViewer.svelte"),
    json: () => import("@/viewers/JsonViewer.svelte"),
  }[kind]());
  let browserModule = null;
  let questionModule = null;
  const loadQuestion = () => (questionModule ??= import("@/questions/QuestionPanel.svelte"));
  let chatModule = null;
  const loadChatPanel = () => (chatModule ??= import("@/chat/ChatPanel.svelte"));
  let activityModule = null;
  let memoryModule = null;
  const loadMemoryPanel = () => (memoryModule ??= import("@/control/MemoryPanel.svelte"));
  const loadActivityPanel = () => (activityModule ??= import("@/control/ActivityPanel.svelte"));
  let boardModule = null;
  const loadBoard = () => (boardModule ??= import("@/boards/BoardPanel.svelte"));
  const loadBrowser = () => (browserModule ??= import("@/browser/BrowserPanel.svelte"));
  let noteModule = null;
  const loadNote = () => (noteModule ??= import("@/notes/CapyNotePanel.svelte"));
  const isFileKind = (kind) => kind === "editor" || kind === "note" || VIEWER_KINDS.includes(kind);
  /** Editors and notes with changes that closing would lose. */
  const nameOf = (p) => (p.state.path ? tabName(p.state.path) : p.kind === "note" ? t("Nota sin guardar") : "");
  const unsaved = (p) => (p.kind === "editor" || p.kind === "note") && Boolean(dirtyPanels[p.id] || (p.kind === "editor" && stateCache.isDirty(p.id)));

  const commands = new CommandRegistry();
  const space = $derived(ws && W.activeSpace(ws));
  /** The tab with the keyboard: what the commands of a panel act on. It can be the side bar (D74). */
  const tab = $derived(ws && W.currentTab(ws));
  /** The tab in view of the tab bar: where files and new panels open. */
  const mainTab = $derived(ws && W.activeTab(ws));
  const sideTab = $derived(W.pinnedTab(space));
  const isSideFocused = $derived(!!tab?.pinned);
  const spUi = $derived(W.spaceUi(space, ui));
  /** capy-web on a small or touch screen (D55): a local view, never written to the shared layout. */
  let view = $state.raw(DESKTOP_VIEW);
  /** Compact view: the one sidebar open over the panel ("nav", "files", "search", "skills", "boards" or "git"), or null. */
  let drawer = $state(null);
  const navVisible = $derived(view.compact ? drawer === "nav" : ui.nav.open);
  // Editor mode pins the explorer; normal mode lets it be hidden for a terminal-first layout.
  const explorerVisible = $derived(view.compact ? drawer === "files" || W.LEFT_VIEWS.includes(drawer) : spUi.mode === "editor" || spUi.filesOpen);
  const gitVisible = $derived(view.compact ? drawer === "git" : spUi.gitOpen);
  const sideVisible = $derived(!!sideTab && (view.compact ? drawer === "side" : spUi.sideOpen));
  const shownTab = $derived(tab ? `${tab.id}\n${tab.focus}` : null);
  let wasSideFocused = false;
  $effect(() => {
    void shownTab;
    // The keyboard left the side bar because another drawer replaced it: that one stays.
    const isReplaced = wasSideFocused && !isSideFocused && untrack(() => drawer) !== "side";
    wasSideFocused = isSideFocused;
    if (!isReplaced) drawer = isSideFocused ? "side" : null;
  });
  $effect(() => {
    // The side bar is out of view in the compact window: the keyboard cannot stay in it.
    if (view.compact && drawer !== "side" && isSideFocused) untrack(() => setWs(W.selectTab(latestWs, mainTab.id)));
  });
  /** Something opens in a panel. The drawer of the side bar stays while its panel has the keyboard. */
  const closeDrawer = () => (drawer = isSideFocused ? "side" : null);
  if (!hasFeature("window")) {
    onDestroy(watchViewport((next) => (view = next)));
    onDestroy(watchScreen((screen) => invoke("screen_tell", { screen }).catch(() => {})));
  }

  /** What the files sidebar shows: one of `W.LEFT_VIEWS`. */
  const leftView = $derived(view.compact ? (W.LEFT_VIEWS.includes(drawer) ? drawer : "explorer") : spUi.leftView);

  function showLeftView(next) {
    if (view.compact) drawer = next === "explorer" ? "files" : next;
    else setSpaceUi(explorerVisible ? { leftView: next } : { filesOpen: true, leftView: next });
  }

  function showSkills() {
    showLeftView("skills");
    // On a phone the focus opens the keyboard over the list.
    if (!view.touch) setTimeout(() => skillsView?.focus(), 0);
  }

  function showGit() {
    if (view.compact) drawer = "git";
    else setSpaceUi({ gitOpen: true });
  }
  const ensureGitModel = (spaceId) => (gitModels[spaceId] ??= createGitModel());
  const gitModel = $derived(space?.id ? gitModels[space.id] : null);
  $effect(() => {
    const id = space?.id;
    if (id && !gitModels[id]) gitModels[id] = createGitModel();
  });

  // Svelte returns the previous value when state is read during a component's teardown, so
  // updates that can come from a destroying panel build on this plain mirror instead.
  let latestWs = null;

  function setWs(next) {
    latestWs = next;
    ws = next;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      invoke("state_save", { name: "workspace", json: W.serialize(ws) });
      for (const space of hostedSpaces(latestWs)) queueSpaceSync(() => pushSpace(space.id));
    }, SAVE_DEBOUNCE_MS);
    countDetached();
    pruneControl();
    boards.keep(new Set(allPanels().filter(({ panel }) => panel.kind === "board").map(({ panel }) => panel.id)));
  }

  // Running terminals of the current machine with no panel here: the tab bar offers them only
  // when there are some. Counted on layout changes, window focus and agent events (no polling).
  let detachedCount = $state(0);
  let detachedTimer;
  function countDetached() {
    clearTimeout(detachedTimer);
    detachedTimer = setTimeout(async () => {
      const current = latestWs && W.activeSpace(latestWs);
      const host = current?.host ?? null;
      if (!current || !hostReady(host)) return (detachedCount = 0);
      const sessions = await invoke("term_list", { host }).catch(() => null);
      if (sessions) detachedCount = detachedSessions(sessions, latestWs, host).length;
    }, SAVE_DEBOUNCE_MS);
  }

  // Layout of every Space kept on its machine (the SSH host, D41, or this one, D45) so any client
  // of that machine resumes it. `spaceSync` holds,
  // per Space, the last copy this client and the host agreed on: the base of a three-way merge.
  let spaceSync = {};
  // Spaces closed while their host was unreachable: the tombstone is written on reconnect, so the
  // host does not hand them back as Spaces "opened on another device".
  let pendingDeletes = {};
  let spaceSyncQueue = Promise.resolve();
  const queueSpaceSync = (job) => (spaceSyncQueue = spaceSyncQueue.then(job, job));
  const hostReady = (host) => !host || sshStatuses[host] === "connected";
  const spaceById = (id) => latestWs?.spaces.find((s) => s.id === id) ?? null;
  const unsavedPanelIds = () => new Set(allPanels().filter(({ panel: p }) => unsaved(p)).map(({ panel: p }) => p.id));
  const saveSpaceSync = () => invoke("state_save", { name: "space-sync", json: JSON.stringify({ synced: spaceSync, pendingDeletes }) }).catch(() => {});

  function forgetSynced(id) {
    if (!spaceSync[id]) return;
    const { [id]: _, ...rest } = spaceSync;
    spaceSync = rest;
    saveSpaceSync();
  }

  async function deleteOnHost(host, id) {
    const ok = await invoke("space_state_delete", { host, id }).then(() => true, () => false);
    const left = (pendingDeletes[host] ?? []).filter((x) => x !== id);
    pendingDeletes = { ...pendingDeletes, [host]: ok ? left : [...left, id] };
    if (!pendingDeletes[host].length) delete pendingDeletes[host];
    forgetSynced(id);
    saveSpaceSync();
  }

  function setSynced(id, stored) {
    spaceSync = { ...spaceSync, [id]: { rev: stored.rev, json: stored.json } };
    saveSpaceSync();
  }

  /** Brings the host's copy into this workspace; returns whether ours must be written back. */
  function adoptStored(id, stored) {
    const local = spaceById(id);
    if (!local) return false;
    const { space, push } = reconcile({ local, stored, synced: spaceSync[id] ?? null, keep: unsavedPanelIds(), home, rescuedTitle: t("Recuperados") });
    if (stored) setSynced(id, stored);
    if (space === local) return push;
    // Panels the other device closed leave like a normal close (its terminals are already gone).
    const kept = new Set((space?.tabs ?? []).flatMap((tab) => panels(tab.tree).map((p) => p.id)));
    const closing = new Set(local.tabs.flatMap((tab) => panels(tab.tree)).filter((p) => !kept.has(p.id)).map((p) => p.id));
    local.tabs.forEach((tab) => panels(tab.tree).filter((p) => !kept.has(p.id)).forEach((p) => forgetEditor(p, local.host ?? null, closing)));
    if (space) {
      setWs(W.updateSpace(latestWs, id, () => space));
      return push;
    }
    forgetSynced(id);
    delete gitModels[id];
    setWs(W.removeSpace(latestWs, id, home));
    return false;
  }

  async function pushSpace(id, retry = true) {
    const space = spaceById(id);
    if (!space || !hostReady(space.host) || !layoutChanged(space, spaceSync[id], home)) return;
    const json = spaceJson(space);
    const res = await invoke("space_state_save", { host: space.host ?? null, id, baseRev: spaceSync[id]?.rev ?? 0, json }).catch(() => null);
    if (res?.saved) return setSynced(id, { rev: res.saved.rev, json });
    if (res?.conflict && retry && adoptStored(id, res.conflict.current)) await pushSpace(id, false);
  }

  async function pullSpace(id) {
    const space = spaceById(id);
    if (!space || !hostReady(space.host)) return;
    const host = space.host ?? null;
    const stored = await invoke("space_state_load", { host, id }).catch(() => undefined);
    if (stored !== undefined && adoptStored(id, stored)) await pushSpace(id);
  }

  /** Adds the host's Spaces opened from another device, then reconciles every Space on it. */
  async function syncHost(host) {
    for (const id of pendingDeletes[host] ?? []) await deleteOnHost(host, id);
    const list = await invoke("space_state_list", { host }).catch(() => []);
    const found = missingSpaces(latestWs, host, list, home);
    if (found.length) {
      setWs({ ...latestWs, spaces: [...latestWs.spaces, ...found.map((f) => f.space)] });
      for (const { stored } of found) setSynced(stored.id, stored);
    }
    for (const space of latestWs.spaces.filter((s) => (s.host ?? null) === (host ?? null))) await pullSpace(space.id);
  }

  function pullHostedSpaces() {
    for (const space of hostedSpaces(latestWs ?? { spaces: [] })) queueSpaceSync(() => pullSpace(space.id));
  }

  const setTab = (fn, tabId = W.currentTab(latestWs).id) => setWs(W.updateTabById(latestWs, tabId, fn));
  const tabOf = (panelId) => W.activeSpace(latestWs).tabs.find((tb) => findPanel(tb.tree, panelId)) ?? null;
  const panelOf = (panelId) => {
    const owner = tabOf(panelId);
    return owner && findPanel(owner.tree, panelId);
  };
  const swapPanel = (oldId, next) => setTab((tb) => ({ ...tb, tree: replacePanel(tb.tree, oldId, next), focus: next.id }), tabOf(oldId)?.id);

  /** The LayoutView of each place: `main` and `side`. */
  const layouts = {};
  const autoDirIn = (tb) => autoDir(layouts[tb.pinned ? "side" : "main"].panelRect(tb.focus));
  /** Opens a panel beside the focused one of the tab in view, never in the side bar. */
  const openBeside = (p, dir = autoDirIn(mainTab)) => setWs(W.splitFocused(W.selectTab(latestWs, mainTab.id), p, dir));

  function goToPanel(tabId, panelId) {
    setWs(W.focusPanel(latestWs, tabId, panelId));
    focusTick++;
  }

  /** The user clicked a panel: unlike `goToPanel`, a zoomed tab stays zoomed. */
  function takeKeyboard(p, tb) {
    if (tb.id !== tab.id || tb.focus !== p.id) setWs(W.updateTabById(W.selectTab(latestWs, tb.id), tb.id, (x) => ({ ...x, focus: p.id })));
  }
  const hasKeyboard = (p, tb) => p.id === tb.focus && tb.id === tab.id && !keyboardHeld && !moves.length;

  function isPanelInView(tb, panelId) {
    const isShown = tb.pinned ? sideVisible && tb.id === sideTab.id : tb.id === mainTab?.id;
    return isShown && (!(tb.zoom || view.compact) || tb.focus === panelId);
  }
  const killPanels = (tree, host = null) => {
    for (const p of panels(tree)) if (p.kind === "terminal" && p.state.sessionId != null) invoke("term_kill", { host, id: p.state.sessionId });
  };

  function patchPanelState(panelId, patch) {
    const current = latestWs;
    const owner = current.spaces.flatMap((s) => s.tabs).find((t) => findPanel(t.tree, panelId));
    if (!owner) return;
    const walk = (n) => (n.type === "panel" ? (n.id === panelId ? { ...n, state: { ...n.state, ...patch } } : n) : { ...n, a: walk(n.a), b: walk(n.b) });
    setWs({ ...current, spaces: current.spaces.map((s) => ({ ...s, tabs: s.tabs.map((t) => (t.id === owner.id ? { ...t, tree: walk(t.tree) } : t)) })) });
  }

  /** Its editor gives the last text, and the answer arrives, when another tab may be in view. */
  const patchQuestion = (panelId, id, patch) => latestWs && takesPatch(latestWs, panelId, id, patch) && patchPanelState(panelId, patch);

  const ZOOM_MIN = 0.5;
  const ZOOM_MAX = 3;

  /** Changes a panel's own zoom by `steps` of 10% (0 resets); terminals and editors scale their font. */
  function zoomPanel(p, steps) {
    const current = p.state.zoom ?? 1;
    const next = steps === 0 ? 1 : Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round((current + steps * 0.1) * 10) / 10));
    if (next !== current) patchPanelState(p.id, { zoom: next === 1 ? undefined : next });
  }

  async function focusedCwd() {
    const p = findPanel(tab.tree, tab.focus);
    if (p?.kind !== "terminal") return space.cwd;
    if (p.state.sessionId == null) return p.state.cwd ?? space.cwd;
    return (await invoke("term_cwd", { host: space.host ?? null, id: p.state.sessionId }).catch(() => null)) ?? p.state.cwd ?? space.cwd;
  }

  async function startHandoff() {
    const p = findPanel(tab.tree, tab.focus);
    const host = space.host ?? null;
    const agent = p?.kind === "terminal" && p.state.sessionId != null ? agentStates[sessionKey(host, p.state.sessionId)]?.agent : null;
    if (!agent) {
      notice = t("Enfoca la terminal de un agente para continuarlo en otro Space.");
      return;
    }
    handoff = { spaceId: space.id, host, cwd: await focusedCwd(), agent, sessionId: p.state.sessionId };
  }

  async function explainAgentState() {
    const p = findPanel(tab.tree, tab.focus);
    const host = space.host ?? null;
    const agent = p?.kind === "terminal" && p.state.sessionId != null ? agentStates[sessionKey(host, p.state.sessionId)]?.agent : null;
    if (!agent) return (notice = t("Enfoca la terminal de un agente para explicar su estado."));
    try {
      const report = await invoke("agent_explain", { host, id: p.state.sessionId });
      if (!report) return (notice = t("La terminal enfocada no tiene un agente en primer plano."));
      await writeText(explainReport(report, { host }));
      notice = t("Informe del agente copiado al portapapeles");
    } catch (e) {
      notice = String(e);
    }
  }

  async function openTerminal(cwd) {
    setWs(W.splitFocused(ws, W.terminalPanel(cwd), autoDirIn(tab)));
  }

  function allPanels() {
    return ws.spaces.flatMap((s) => s.tabs.flatMap((t) => panels(t.tree).map((p) => ({ space: s, tab: t, panel: p }))));
  }

  const newTab = newTabIntent();

  function openInNewTab(panel) {
    setWs(W.addTab(latestWs, { ...W.newTab(space.cwd), tree: panel, focus: panel.id }));
    focusTick++;
  }

  /**
   * Opens a file in its viewer (by extension) or the editor. A position or `as: "editor"` forces
   * the editor; `split` keeps the current panel (side-by-side preview).
   */
  function openFile(path, position = null, { as = null, split = false, newTab: inNewTab = newTab.take() } = {}) {
    closeDrawer();
    const kind = as ?? (position ? "editor" : viewerFor(path) ?? "editor");
    if (inNewTab) return openInNewTab(makePanel(kind, kind === "editor" ? { path, goto: position } : { path }));
    const inSpace = allPanels().find(({ space: s, panel: p }) => s.id === space.id && p.kind === kind && p.state.path === path);
    if (inSpace) {
      goToPanel(inSpace.tab.id, inSpace.panel.id);
      if (position) setTimeout(() => editorRefs[inSpace.panel.id]?.gotoPosition(position.line, position.col), 0);
      return;
    }
    const editor = makePanel(kind, kind === "editor" ? { path, goto: position } : { path });
    const reusable = !split && panels(mainTab.tree).find((p) => (p.kind === "editor" && !dirtyPanels[p.id]) || VIEWER_KINDS.includes(p.kind));
    if (reusable) {
      stateCache.drop(reusable.id);
      setWs(W.selectTab(latestWs, mainTab.id));
      swapPanel(reusable.id, editor);
      return;
    }
    openBeside(editor);
  }

  /** `selected`: `{ kind, name }` of what to show; null leaves what its panel had. */
  function openMemory(selected = null) {
    closeDrawer();
    if (space.host) return (notice = t("La memoria solo existe en los espacios de esta máquina"));
    const open = space.tabs.flatMap((tb) => panels(tb.tree).map((panel) => ({ tb, panel }))).find(({ panel }) => panel.kind === "memory");
    if (!open) return openInNewTab(makePanel("memory", selected ? { selected } : {}));
    goToPanel(open.tb.id, open.panel.id);
    if (selected) patchPanelState(open.panel.id, { selected });
  }

  /** What the user wants every agent of the Space to know. */
  async function openInstructions() {
    const { id } = space;
    const opened = await invoke("space_memory_open", memoryOf(space)).catch((e) => void (notice = String(e)));
    // It can wait for the agents that are writing: the page of a Space does not open in another.
    if (!opened || space.id !== id) return;
    openFile(opened.path.replace(/[^/]+$/, "instructions.md"), null, { as: "editor" });
    if (opened.notice) notice = opened.notice;
  }

  /** Of the active Space, when it is of this machine: what its agents did or told each other. */
  let spaceEvents = $state({ id: null, signals: [], events: [] });
  /** The last event the user saw of each Space, in this session. */
  let seenEvents = $state({});

  const eventsSignals = $derived(spaceEvents.id === space?.id ? spaceEvents.signals.join("\n") : "");
  /** For the Memory panel: the same one while the Space is the same, whatever else changes in it. */
  const memorySpaceKey = $derived(space && !space.host ? JSON.stringify(spaceOfMemory(space)) : null);
  const memorySpace = $derived(memorySpaceKey && JSON.parse(memorySpaceKey));
  const unseenEvents = $derived(unseenCount(spaceEvents.events, seenEvents[spaceEvents.id]));
  const spaceHistory = createHistory({
    spaceOf: () => space,
    read: (of) => invoke("space_events", { space: of }),
    onChange: (loaded) => {
      const { id, events } = loaded;
      // What was there before opening capy is not news.
      if (id && !(id in seenEvents)) seenEvents = { ...seenEvents, [id]: events[0]?.id ?? null };
      spaceEvents = loaded;
    },
  });

  /** What the agents of this machine and the user write to each other. */
  let chat = $state.raw(null);
  let chatNow = $state(Date.now() / 1000);
  const localAgents = $derived(agentListEntries.filter((entry) => !entry.host));
  const rooms = $derived(chat && ws ? conversations(chat, { spaces: ws.spaces.filter((s) => !s.host), agents: localAgents, currentSpace: space?.host ? null : space?.id }, chatNow) : []);
  const unreadChat = $derived(unreadForUser(rooms));
  let chatSeq = 0;
  let chatShown = 0;
  let chatTimer;
  async function loadChat() {
    const seq = ++chatSeq;
    const loaded = await invoke("chat_read").catch((e) => void console.error("chat_read", e));
    if (!loaded || seq < chatShown) return;
    chatShown = seq;
    chat = loaded;
    chatNow = Date.now() / 1000;
  }
  $effect(() => {
    void chatNow;
    const now = Date.now() / 1000;
    const next = Object.values(chat?.listening ?? {})
      .map(Number)
      .filter((until) => until > now)
      .sort((a, b) => a - b)[0];
    if (next == null) return;
    const timer = setTimeout(() => {
      chatNow = Date.now() / 1000;
      // One that listens again and again tells no change, only a later time.
      loadChat();
    }, Math.max(0, (next - now) * 1000) + 20);
    return () => clearTimeout(timer);
  });

  /** The last notices of the agents, the same in every window and browser (D76). */
  let notices = $state.raw({ signal: null, notices: [] });
  let seenNotice = $state(readSeen());
  let noticesTimer;
  let noticesSeq = 0;
  let noticesShown = 0;
  async function loadNotices() {
    const seq = ++noticesSeq;
    const loaded = await invoke("notices_list").catch((e) => void console.error("notices_list", e));
    if (!loaded || seq < noticesShown) return;
    noticesShown = seq;
    notices = loaded;
  }

  function markNoticesSeen() {
    const newest = notices.notices[0]?.id;
    if (newest) saveSeen((seenNotice = newest));
  }

  /** Only the desktop window hears the agents, so it is the one that tells. */
  function tellNotice(notice) {
    if (!hasFeature("desktopApps")) return;
    invoke("notice_add", { notice }).then(loadNotices, (e) => console.error("notice_add", e));
  }

  const tellQuestion = (text, tab) => tellNotice({ kind: "question", title: t("Un agente te pregunta"), text, tab });

  async function openNotice(notice) {
    if (!notice || !placeOf(latestWs, notice, labelFor)) return noticeBell?.open();
    closeDrawer();
    setWs(W.selectTab(latestWs, notice.tab));
    focusTick++;
  }

  async function openNoticeById(id) {
    await loadNotices();
    const notice = notices.notices.find((one) => one.id === id);
    // Its tab may be one that the desktop opened after this browser looked.
    if (notice && !placeOf(latestWs, notice, labelFor)) await queueSpaceSync(() => syncHost(null));
    openNotice(notice);
  }
  let noticeBell = $state();

  /** A message to scroll to and mark when the chat panel opens or is already open. */
  let chatTarget = $state(null);
  let chatTargetTick = 0;

  /** Shows the chat of this Space, in the conversation of a message if there is one. */
  let chatOpening = 0;
  async function openChat(number = null, { conversation: chosen = null } = {}) {
    const turn = ++chatOpening;
    closeDrawer();
    if (number != null && !conversationOf(rooms, number)) {
      const { id } = space;
      await loadChat();
      if (space?.id !== id || turn !== chatOpening) return;
    }
    const conversation = chosen ?? conversationOf(rooms, number) ?? conversationOf(rooms, unreadChat.first);
    const target = number == null && !chosen ? null : { number, tick: ++chatTargetTick };
    const open = space.tabs.flatMap((tb) => panels(tb.tree).map((panel) => ({ tb, panel }))).find(({ panel }) => panel.kind === "chat");
    if (!open) {
      const panel = makePanel("chat", conversation ? { conversation } : {});
      chatTarget = target ? { panelId: panel.id, ...target } : null;
      return openInNewTab(panel);
    }
    goToPanel(open.tb.id, open.panel.id);
    if (conversation) patchPanelState(open.panel.id, { conversation });
    chatTarget = target ? { panelId: open.panel.id, ...target } : null;
  }

  /** A notice that leaves by itself: a board hides under what covers it. */
  function hint(text) {
    notice = text;
    setTimeout(() => notice === text && (notice = ""), 6000);
  }

  async function openOrchestratorChat() {
    if (space?.host) return hint(t("Solo los espacios de esta máquina tienen orquestador"));
    if (!chat) await loadChat();
    const key = space?.id ? orchestratorRoom(rooms, space.id) : null;
    if (!key) {
      hint(t("Este espacio no tiene orquestador: elígelo en la lista del chat"));
      return openChat();
    }
    return openChat(null, { conversation: key });
  }

  async function leadOrchestrator(spaceId, who) {
    try {
      await invoke("chat_lead", { space: spaceId, who });
      await loadChat();
    } catch (e) {
      notice = String(e);
    }
  }

  /** Which of these agents leads the current Space. */
  function pickOrchestrator(agents) {
    const spaceId = space.id;
    palette = {
      initial: "",
      picker: {
        placeholder: t("¿Qué agente dirige {space}?", { space: space.name }),
        items: agents.map((one) => ({ key: one.key, label: one.isNamed ? one.name : t("Sin nombre"), detail: [one.agent, one.tab].filter(Boolean).join(" · "), iconUrl: agentIcon(one.agent) })),
        onPick: ({ key }) => {
          const { terminal, started } = agents.find((one) => one.key === key);
          leadOrchestrator(spaceId, [terminal, started]);
        },
      },
    };
  }

  function clearChat(list) {
    const { rooms: cleared, ...question } = clearQuestion(list);
    askConfirm({
      ...question,
      run: async () => {
        await invoke("chat_clear", { rooms: cleared }).catch((e) => (notice = String(e)));
        loadChat();
      },
    });
  }

  /** A kind of panel that a Space has once: goes to it, or opens it in a tab. */
  function openOnly(kind) {
    closeDrawer();
    const open = space.tabs.flatMap((tb) => panels(tb.tree).map((panel) => ({ tb, panel }))).find(({ panel }) => panel.kind === kind);
    if (open) return goToPanel(open.tb.id, open.panel.id);
    openInNewTab(makePanel(kind, {}));
  }

  const openActivity = () => openOnly("activity");

  /** The list of the side bar goes to a tab of its own: the side bar gives its place back to the files. */
  function openLeftViewInTab() {
    const kind = leftView;
    if (!view.compact) setSpaceUi({ leftView: "explorer" });
    openOnly(kind);
  }

  function markEventsSeen() {
    const first = spaceEvents.events[0];
    if (first && spaceEvents.id) seenEvents = { ...seenEvents, [spaceEvents.id]: first.id };
  }

  async function openActivityEvent(event) {
    if (event.kind === "message") return openChat(Number(event.id.slice(1)));
    if (event.kind === "topic" || event.kind === "decision" || event.kind === "task") {
      const { host, id } = space ?? {};
      if (host) return (notice = t("La memoria solo existe en los espacios de esta máquina"));
      const path = await invoke("space_memory_file", { ...memoryOf(space), kind: event.kind, what: event.what }).catch((e) => void (notice = String(e)));
      if (!path || space?.id !== id) return;
      return openMemory(entryOf(path));
    }
    return openMemory();
  }

  /** The titles of the board in each panel, `{ [panelId]: { id, titles } }`, `id` being its board. */
  let boardTitles = $state({});

  /** Shows an earlier board in the panel of its agent, or in a new tab, and takes the user there. */
  function openBoard(board, spaceId = space.id) {
    closeDrawer();
    const { ws: next, tabId, panelId } = showBoard(W.selectSpace(latestWs, spaceId), spaceId, board);
    if (tabId) {
      setWs(next);
      return goToPanel(tabId, panelId);
    }
    const { agent: _, ...state } = board;
    const panel = makePanel("board", state);
    setWs(W.addTab(next, { ...W.newTab(space.cwd, board.title), tree: panel, focus: panel.id }));
    focusTick++;
  }

  function deleteBoard(board) {
    askConfirm({
      message: t("¿Borrar el tablero «{title}»?", { title: board.title }),
      detail: t("Se cierra si está abierto, y no se puede recuperar."),
      action: t("Borrar"),
      run: async () => {
        try {
          await invoke("board_delete", { id: board.id });
          setWs(W.deleteBoard(latestWs, board.id));
        } catch (e) {
          notice = String(e);
        }
        focusTick++;
      },
    });
  }

  /** `capyd` can repeat the number of a terminal: `started` tells, once the chat is read. */
  function boardsOfAgent({ spaceId, sessionId }) {
    const started = chat?.open.find(([terminal]) => terminal === sessionId)?.[1];
    return boardsOf(ws.spaces.find((s) => s.id === spaceId)).filter((board) => board.terminal === sessionId && (started == null || board.started === started));
  }

  function showBoards() {
    showLeftView("boards");
    if (!view.touch) setTimeout(() => boardsView?.focus(), 0);
  }
  const panelsInView = (one) => (one.zoom || view.compact ? [findPanel(one.tree, one.focus)].filter(Boolean) : panels(one.tree));
  const shownBoards = $derived(leftView === "boards" || [mainTab, sideVisible ? sideTab : null].some((one) => one && panelsInView(one).some((p) => p.kind === "boards")) ? new Set([mainTab, sideVisible ? sideTab : null].flatMap((one) => (one ? panelsInView(one) : [])).filter((p) => p.kind === "board").map((p) => p.state.id)) : null);

  /** The boards of one agent, to choose without leaving the place. */
  function pickBoard(list, spaceId) {
    const shown = new Set(panels(tab.tree).map((p) => p.state.id));
    palette = {
      initial: "",
      picker: {
        placeholder: t("Tableros de este agente"),
        items: list.map((board) => ({ key: board.id, label: board.title, detail: [board.agent, dateTimeAgo(boardTime(board.id))].filter(Boolean).join(" · "), icon: "board", active: shown.has(board.id) })),
        onPick: ({ key }) => openBoard(list.find((board) => board.id === key), spaceId),
      },
    };
  }

  function pickBoardSection(panel, titles) {
    palette = {
      initial: "",
      picker: {
        placeholder: t("Secciones"),
        items: titles.map(({ text, level }, i) => ({ key: String(i), label: "\u2003".repeat(level - 1) + text, icon: "lines" })),
        onPick: ({ key }) => boardRefs[panel.id]?.goToTitle(Number(key)),
      },
    };
  }

  function boardControls(p) {
    const { previous, next } = neighbours(space, p.state);
    const titles = boardTitles[p.id]?.id === p.state.id ? boardTitles[p.id].titles : [];
    return [
      ...(previous || next ? [
        { label: t("Tablero anterior"), icon: "chevronLeft", disabled: !previous, run: () => openBoard(previous) },
        { label: t("Tablero siguiente"), icon: "chevronRight", disabled: !next, run: () => openBoard(next) },
      ] : []),
      ...(titles.length >= 3 ? [{ label: t("Secciones"), icon: "lines", run: () => pickBoardSection(p, titles) }] : []),
      { label: t("Tableros del espacio"), icon: "board", run: showBoards },
    ];
  }

  /** The chat is of this machine, also while the user is in a Space of another. */
  function openFromChat(path) {
    if (space.host) notice = t("Ese archivo está en esta máquina: ábrelo desde un espacio local");
    else openFile(path);
  }

  /** A palette note lives only in its staging folder until Ctrl+S asks where to save it. */
  function newNote() {
    const panel = makePanel("note", { path: "" });
    if (newTab.take()) return openInNewTab(panel);
    openBeside(panel);
  }

  const BROWSER_PANEL_KEY = "capy.browser.last";
  const stored = (key, fallback = null) => { try { return JSON.parse(localStorage.getItem(key)) ?? fallback; } catch { return fallback; } };

  /** Opens a page in a new panel beside the focused one; `choice` = `{ url, browser, profile }`. */
  function openBrowserPanel(choice) {
    try { localStorage.setItem(BROWSER_PANEL_KEY, JSON.stringify({ browser: choice.browser, profile: choice.profile })); } catch {}
    const next = makePanel("browser", { url: choice.url, browser: choice.browser, profile: choice.profile, title: choice.name ?? "" });
    if (newTab.take()) return openInNewTab(next);
    openBeside(next);
    focusTick++;
  }

  /** Opens a page in the user's own browser (see `launchBrowser`). */
  async function launchPage(page) {
    try {
      const opened = await launchBrowser({ invoke, openUrl, storage: localStorage }, page);
      if (!opened) notice = t("No se encontró ningún navegador Chromium (Chrome, Chromium, Brave, Vivaldi, Edge u Opera).");
    } catch (e) {
      notice = String(e);
    }
  }

  const openInPanel = panelOpener({
    browsers: () => invoke("browser_list"),
    last: () => stored(BROWSER_PANEL_KEY),
    open: openBrowserPanel,
    openOutside: openUrl,
    ask: (url) => (browserDialog = { url }),
  });

  /** Opens a saved web panel, or any address; `options` of `panelOpener`. */
  function openWebPanel(wanted, options) {
    if (wanted.window) return launchPage({ ...wanted, app: true });
    return openInPanel(wanted, options).catch((e) => (notice = String(e)));
  }

  onLink(linkFollower({
    hasPanels: () => hasFeature("desktopApps"),
    intent: newTab,
    browsers: () => invoke("browser_list"),
    panels: () => allPanels().filter((p) => p.space.id === space.id),
    focus: ({ tab: shown, panel }) => goToPanel(shown.id, panel.id),
    open: (url, browsers) => openWebPanel({ url }, { found: browsers, isLink: true }),
    ask: (url) => (browserDialog = { url, place: "browser" }),
  }));

  function changePanelBrowser(p, choice) {
    // The page stays in the old browser: a new panel id loads it in the new one.
    const next = makePanel("browser", { ...p.state, ...choice, title: "", held: undefined });
    invoke("browser_close", { panel: p.id }).catch(() => {});
    swapPanel(p.id, next);
  }

  // One palette command per saved web panel, kept in step with settings.json.
  let webPanelCommands = [];
  $effect(() => {
    const list = parseWebPanels(settings["webPanels.list"]);
    untrack(() => {
      for (const drop of webPanelCommands) drop();
      const panels = hasFeature("desktopApps") ? list : list.filter((panel) => !panel.window);
      webPanelCommands = hasFeature("webPanels") ? panels.map((panel) => commands.register(`webPanel.${panel.name}`, t("Panel web: {name}", { name: panel.window ? `${panel.name} ↗` : panel.name }), () => openWebPanel(panel))) : [];
    });
  });

  function refreshGit(delay = 250) {
    clearTimeout(gitTimer);
    gitTimer = setTimeout(async () => {
      const sp = latestWs && W.activeSpace(latestWs);
      const dir = sp?.cwd;
      if (!dir) return;
      const host = sp.host ?? null;
      const seq = ++gitSeq;
      const followed = W.spaceUi(sp, ui).gitFollow === "terminal" ? followDirs[sp.id] : null;
      const targets = [dir, ...(sp.gitRepos ?? []), ...(followed ? [followed] : [])];
      // null: it has no repository. undefined: git could not tell.
      const results = await Promise.all(targets.map((d) => invoke("git_status", { dir: d, host }).catch(() => undefined)));
      if (seq !== gitSeq) return;
      const seen = new Set();
      const next = [];
      for (const st of results) {
        if (!st?.root || seen.has(st.root)) continue;
        seen.add(st.root);
        next.push(st);
      }
      gitStatuses = next;
      gitFolders = targets.filter((_, i) => results[i] !== undefined);
      invoke("git_watch", { roots: next.map((s) => s.root), host });
      gitTick++;
    }, delay);
  }

  async function scanGitRepos(depth) {
    const sp = latestWs && W.activeSpace(latestWs);
    if (!sp?.cwd || gitScanning) return;
    gitScanning = true;
    try {
      const found = await invoke("git_discover", { dir: sp.cwd, maxDepth: depth, host: sp.host ?? null });
      const existing = new Set([...(sp.gitRepos ?? []), ...gitStatuses.map((s) => s.root)]);
      const fresh = found.filter((r) => !existing.has(r));
      if (!fresh.length) {
        notice = t("No se encontraron repositorios nuevos.");
        return;
      }
      setWs(W.addSpaceGitRepos(latestWs, sp.id, fresh));
      notice = tn(fresh.length, "Se agregó 1 repositorio.", "Se agregaron {n} repositorios.");
      refreshGit(0);
    } catch (e) {
      notice = String(e);
    } finally {
      gitScanning = false;
    }
  }

  function addGitRepo(root) {
    const sp = latestWs && W.activeSpace(latestWs);
    if (!sp || !root) return;
    let next = W.addSpaceGitRepos(latestWs, sp.id, [root]);
    next = W.setSpaceActiveGitRepo(next, sp.id, root);
    setWs(next);
    refreshGit(0);
  }

  function removeGitRepo(root) {
    const sp = latestWs && W.activeSpace(latestWs);
    if (!sp || !root) return;
    setWs(W.removeSpaceGitRepo(latestWs, sp.id, root));
    refreshGit(0);
  }

  function selectGitRepo(root) {
    const sp = latestWs && W.activeSpace(latestWs);
    if (!sp || !root) return;
    setWs(W.setSpaceActiveGitRepo(latestWs, sp.id, root));
  }

  /** Opens a diff, reusing a diff panel of the same tab so browsing changes does not pile up splits. */
  function openDiff(state) {
    closeDrawer();
    if (newTab.take()) {
      const panel = makePanel("diff", state);
      openInNewTab(panel);
      return panel.id;
    }
    const existing = panels(mainTab.tree).find((p) => sameDiffPanel(p, state));
    if (existing) {
      setWs(W.focusPanel(latestWs, mainTab.id, existing.id));
      return existing.id;
    }
    const diff = makePanel("diff", state);
    const reusable = !state.compare && panels(mainTab.tree).find((p) => p.kind === "diff" && !p.state.compare);
    if (reusable) {
      setWs(W.selectTab(latestWs, mainTab.id));
      swapPanel(reusable.id, diff);
      return diff.id;
    }
    openBeside(diff);
    return diff.id;
  }

  /** Opens a single-file diff alone in a new tab, named after the file. */
  function openDiffInNewTab(state) {
    const panel = makePanel("diff", state);
    setWs(W.addTab(latestWs, { ...W.newTab(space.cwd), tree: panel, focus: panel.id, title: splitPath(state.path).name }));
  }

  function compareEditor(path, text) {
    const id = openDiff({ path, compare: true });
    compareTexts.set(id, text);
  }

  /** Where a daemon session lives in the workspace, if any panel shows it. */
  function locateSession(host, sessionId) {
    return allPanels().find(({ space: s, panel: p }) => (s.host ?? null) === (host ?? null) && p.kind === "terminal" && p.state.sessionId === sessionId) ?? null;
  }

  const agentView = (a) => (a ? { ...a, name: a.agent, icon: agentIcon(a.agent) } : null);

  /** Whether icons of files can be drawn; read again with the theme, which has light variants. */
  function areFileIconsReady() {
    void themeTick;
    return iconsReady;
  }

  /** The most urgent agent of a tab of the active Space. */
  function tabAgent(t) {
    const found = panels(t.tree).map((p) => agentView(agentOfPanel(p))).filter(Boolean);
    const state = mostUrgent(found.map((a) => a.state));
    return found.find((a) => a.state === state) ?? null;
  }

  /** The icon of a tab, looking for its agents on the machine of its Space. */
  const iconOfTab = (t, host = space.host ?? null) => tabIcon(t, { agentOf: (p) => agentView(agentOfPanel(p, host)), iconsReady: areFileIconsReady() });

  function switchIcon(item) {
    const s = latestWs?.spaces.find((sp) => sp.id === item.spaceId);
    if (item.kind === "space") return s ? { badge: s } : {};
    const tb = s?.tabs.find((tb) => tb.id === item.id);
    return tb ? { icon: iconOfTab(tb, s.host ?? null) } : {};
  }

  async function pickSpaceIcon(spaceId) {
    const manifest = await fetch("/icons/manifest.json").then((r) => r.json()).catch(() => null);
    const current = latestWs.spaces.find((sp) => sp.id === spaceId);
    palette = {
      initial: "",
      picker: {
        placeholder: t("Ícono para «{name}» (Material Icon Theme)", { name: current?.name ?? "" }),
        items: [{ label: t("Letra inicial (sin ícono)"), key: "", icon: current?.name?.[0]?.toUpperCase() ?? "A" }, ...iconNames(manifest).map((name) => ({ label: name, key: name, iconUrl: `/icons/${name}.svg`, active: name === current?.icon }))],
        onPick: (item) => setWs(W.updateSpace(latestWs, spaceId, (sp) => ({ ...sp, icon: item.key || null }))),
      },
    };
  }

  /** Pastes a note's prompt into an agent terminal (the active tab's first, else any), after asking. */
  function sendToAgent(markdown) {
    const candidates = allPanels().filter(({ space: s, panel: p }) => agentOfPanel(p, s.host ?? null));
    if (!candidates.length) return (notice = t("No hay ninguna terminal con un agente"));
    const target = candidates.find(({ tab: t }) => t.id === mainTab.id) ?? candidates.find(({ space: s }) => s.id === space.id) ?? candidates[0];
    const agent = agentOfPanel(target.panel, target.space.host ?? null).agent;
    askConfirm({
      message: t("¿Enviar el prompt a {agent}?", { agent }),
      detail: t("Se pega en su terminal sin pulsar Enter; revísalo y envíalo desde ahí."),
      action: t("Pegar en el agente"),
      run: () => invoke("term_input", { host: target.space.host ?? null, id: target.panel.state.sessionId, data: `\x1b[200~${markdown}\x1b[201~` }).catch((e) => (notice = String(e))),
    });
  }

  function agentOfPanel(p, host = space?.host ?? null) {
    const a = p.kind === "terminal" && p.state.sessionId != null ? agentStates[sessionKey(host, p.state.sessionId)] : null;
    if (!a?.agent) return null;
    const state = shownState(a.state, reportOf(host, p.state.sessionId), asksIn(host, p.state.sessionId, a.agent));
    return state === a.state ? a : { ...a, state };
  }

  const reportOf = (host, sessionId) => (host ? undefined : controlReports[sessionId]);
  /** Whether that terminal has a question waiting in a panel. */
  const asksIn = (host, sessionId, agent) => !host && hasOpenQuestion(ws, sessionId, agent);

  /** The daemon saw a change: the report of that terminal may be void now. */
  function updateReport(id, change) {
    const { [id]: report, ...others } = controlReports;
    const kept = afterState(report, change);
    if (kept !== (report ?? null)) controlReports = kept ? { ...others, [id]: kept } : others;
  }

  function onAgentEvent(event) {
    const host = event.host ?? null;
    const key = sessionKey(host, event.id);
    const state = normalizeState(event.state);
    const known = agentStates[key];
    const prev = shownState(known?.state ?? "idle", reportOf(host, event.id), asksIn(host, event.id, known?.agent));
    if (!host) updateReport(event.id, { sameAgent: Boolean(event.agent) && (known?.agent ?? event.agent) === event.agent, next: state });
    const next = shownState(state, reportOf(host, event.id), asksIn(host, event.id, event.agent));
    if (!host) controlAsked = stillAsked(controlAsked, event.id, known?.agent, event.agent);
    if (!agentStates[key]) countDetached();
    if (event.agent && agentStates[key]?.agent !== event.agent) noteAgentUse(host, event.agent);
    agentStates = { ...agentStates, [key]: { agent: event.agent, state } };
    const where = latestWs && locateSession(host, event.id);
    const visible = !!where && isPanelInView(where.tab, where.panel.id);
    const now = Date.now();
    if (!event.agent || !shouldNotify({ prev, next, visible, focused: document.hasFocus(), lastAt: lastNotified[key] ?? 0, now })) return;
    lastNotified[key] = now;
    const place = where ? `${where.space.name} › ${labelFor(where.tab)}` : "terminal";
    const title = next === "done" ? t("{agent} terminó", { agent: event.agent }) : t("{agent} te espera", { agent: event.agent });
    // Its question is already in the bell.
    if (host || !hasOpenQuestion(latestWs, event.id, event.agent)) tellNotice({ kind: "agent", title, text: place, tab: where?.tab.id ?? "" });
    if (hasFeature("desktopNotifications")) invoke("notify_desktop", { title, body: place });
    else if (!isToldByPush()) notifyBrowser(title, place, key);
  }

  let agentConfig = $state.raw(DEFAULT_AGENTS);
  /** Agent programs found on each machine (key: `machineKey`), looked up once per machine and agent list. */
  let installedPrograms = $state({});
  const launchOptions = $derived(launchMenu(agentConfig, ui.agentsUsed?.[machineKey(space?.host ?? null)] ?? [], installedPrograms[machineKey(space?.host ?? null)] ?? null));

  async function lookUpAgentPrograms(host) {
    const key = machineKey(host);
    const names = launchPrograms(agentConfig);
    // On failure (an older server worker) the menu keeps offering every agent.
    const found = await invoke("programs_installed", { host, names }).catch(() => null);
    if (found) installedPrograms = { ...installedPrograms, [key]: found };
  }

  $effect(() => {
    void agentConfig;
    const host = space?.host ?? null;
    if (!(machineKey(host) in untrack(() => installedPrograms))) lookUpAgentPrograms(host);
  });

  /** Remembers which agents run on each machine, so the new-tab menu offers those first. */
  function noteAgentUse(host, name) {
    const next = recordAgentUse(ui.agentsUsed, host, name);
    if (next !== ui.agentsUsed) saveUi({ ...ui, agentsUsed: next });
  }

  /** A new tab whose shell types the agent's command: it inherits the login shell's PATH and stays a shell after. */
  function launchAgent(agent) {
    noteAgentUse(space.host ?? null, agent.name);
    runInTerminal({ kind: "agent", command: launchCommand(agent), name: agent.name, place: "tab", keepOpen: true });
  }
  const agentIcon = (name) => agentIconUrl(agentConfig, name);
  const configuredAgentIcon = (name) => (agentConfig.some((a) => a.name === name) ? agentIcon(name) : null);

  async function loadAgents() {
    let next = DEFAULT_AGENTS;
    try {
      const text = await invoke("config_read", { name: "agents" });
      next = text ? parseAgents(JSON.parse(text)) : DEFAULT_AGENTS;
    } catch (e) {
      notice = t("agents.json inválido: {error}", { error: e });
    }
    agentConfig = next;
    installedPrograms = {};
    await invoke("agents_set", { agents: toSpecs(agentConfig) }).catch(() => {});
  }

  const agentEntries = $derived.by(() => {
    if (!ws) return [];
    const out = [];
    for (const { space: s, tab: t, panel: p } of allPanels()) {
      const a = agentOfPanel(p, s.host ?? null);
      if (a) out.push({ key: sessionKey(s.host ?? null, p.state.sessionId), sessionId: p.state.sessionId, host: s.host ?? null, panelId: p.id, tabId: t.id, spaceId: s.id, agent: a.agent, state: a.state, space: s.name, label: labelFor(t), cwd: p.state.cwd ?? "" });
    }
    return out;
  });

  /** The Space a terminal of `host` opens in: the current one if it is on that machine. */
  function spaceForHost(host) {
    if (space && (space.host ?? null) === (host ?? null)) return space;
    return ws?.spaces.find((s) => !s.archived && (s.host ?? null) === (host ?? null)) ?? null;
  }

  // The list also shows agents running in terminals that have no panel here (opened by another
  // client, or a panel closed without killing its terminal): selecting one opens it.
  const agentListEntries = $derived.by(() => [
    ...agentEntries,
    ...detachedAgents(agentStates, ws, spaceForHost).map((e) => ({ ...e, space: t("sin panel"), label: t("terminal {id}", { id: e.sessionId }), cwd: "" })),
  ]);

  /** Opens a running capyd session in a new tab of `spaceId`, attached (never respawned). */
  function openSession(spaceId, sessionId, cwd = null) {
    setWs(W.addTerminalTab(latestWs ?? ws, spaceId, { cwd, sessionId }));
    focusTick++;
  }

  async function copyTerminalSelection() {
    const p = findPanel(tab.tree, tab.focus);
    if (p?.kind !== "terminal" || p.state.sessionId == null) return (notice = t("Enfoca una terminal con texto seleccionado"));
    const text = await invoke("term_selection_text", { host: space.host ?? null, id: p.state.sessionId }).catch(() => null);
    if (!text) return (notice = t("No hay texto seleccionado en la terminal"));
    await writeText(text).then(() => (notice = t("Copiado")), (e) => (notice = String(e)));
  }

  async function pickSession() {
    const host = space.host ?? null;
    const sessions = await invoke("term_list", { host }).catch(() => []);
    const list = detachedSessions(sessions, latestWs ?? ws, host);
    if (!list.length) return (notice = t("No hay terminales en curso fuera de tu layout"));
    const spaceId = space.id;
    palette = {
      initial: "",
      picker: {
        placeholder: t("Elige la terminal en curso que quieres abrir"),
        items: list.map((s) => ({ key: String(s.id), label: sessionName(s), detail: s.cwd ?? "", iconUrl: s.agent ? agentIcon(s.agent) : "/icons/console.svg" })),
        onPick: (item) => openSession(spaceId, Number(item.key), list.find((s) => String(s.id) === item.key)?.cwd ?? null),
        action: { label: t("Cerrar todas ({n})", { n: list.length }), danger: true, run: () => closeDetachedSessions(host) },
      },
    };
  }

  /** Ends every running terminal of `host` without a panel here, after a red confirmation. */
  async function closeDetachedSessions(host = space.host ?? null) {
    if (!hostReady(host)) return (notice = t("Desconectado de {host}", { host }));
    let sessions;
    try {
      sessions = await invoke("term_list", { host });
    } catch (e) {
      return (notice = String(e));
    }
    const list = detachedSessions(sessions, latestWs ?? ws, host);
    const { count, agents } = closeAllSummary(list);
    if (!count) return (notice = t("No hay terminales en curso fuera de tu layout"));
    askConfirm({
      message: tn(count, "¿Cerrar 1 terminal en curso?", "¿Cerrar {n} terminales en curso?"),
      detail: [
        tn(count, "Se cierra 1 terminal y los procesos que corren en ella.", "Se cierran {n} terminales y los procesos que corren en ellas."),
        agents ? tn(agents, "Incluye 1 agente.", "Incluye {n} agentes.") : "",
        t("También las que estén abiertas en otra ventana o en el navegador."),
      ].filter(Boolean).join(" "),
      action: t("Cerrar terminales"),
      run: async () => {
        const now = await invoke("term_list", { host }).catch(() => []);
        const targets = stillDetached(list.map((s) => s.id), now, latestWs ?? ws, host);
        const results = await Promise.allSettled(targets.map((s) => invoke("term_kill", { host, id: s.id })));
        const failed = results.filter((r) => r.status === "rejected");
        const closed = tn(results.length - failed.length, "1 terminal cerrada", "{n} terminales cerradas");
        notice = failed.length ? `${closed} · ${tn(failed.length, "1 no se pudo cerrar", "{n} no se pudieron cerrar")}: ${failed[0].reason}` : closed;
        countDetached();
      },
    });
  }

  function selectAgent(entry) {
    if (entry.detached) return openSession(entry.spaceId, entry.sessionId);
    goToPanel(entry.tabId, entry.panelId);
  }

  function goToAgentTerminal(sessionId) {
    const entry = agentListEntries.find((one) => one.sessionId === sessionId && !one.host);
    if (entry) return selectAgent(entry);
    const found = locateSession(null, sessionId);
    if (found) return goToPanel(found.tab.id, found.panel.id);
  }

  /** Looks for a newer release; in "auto" mode installs it right away (it applies on restart). */
  async function checkUpdates(manual = false) {
    const mode = settings["updates.mode"] ?? "auto";
    if (!hasFeature("updates")) return;
    if ((mode === "off" && !manual) || update?.state === "installing" || update?.state === "ready") return;
    let info;
    try {
      info = await invoke("update_check");
    } catch (e) {
      if (manual) notice = t("No se pudo buscar actualizaciones: {error}", { error: e });
      return;
    }
    if (!info.enabled) {
      if (manual) notice = t("Esta compilación es local y no se actualiza sola; usa install.sh para instalar los releases.");
      return;
    }
    if (!info.available) {
      if (manual) notice = t("capy está al día (v{version})", { version: info.current });
      return;
    }
    update = { state: "available", version: info.latest, protocolChanged: false };
    if (mode === "auto" || manual) installUpdate();
  }

  async function installUpdate() {
    if (!update || update.state !== "available") return;
    const version = update.version;
    update = { ...update, state: "installing" };
    try {
      const done = await invoke("update_install");
      update = { state: "ready", version: done.version, protocolChanged: done.protocol_changed };
    } catch (e) {
      update = { state: "available", version, protocolChanged: false };
      notice = t("No se pudo actualizar: {error}", { error: e });
    }
  }

  /** Into the new version if one is installed; terminals survive unless the daemon protocol changed. */
  function restart() {
    const pending = W.unsavedPanels(ws, dirtyPanels);
    const plan = restartPlan(update, pending.map(({ space, panel }) => (ws.spaces.length > 1 ? `${nameOf(panel)} (${space.name})` : nameOf(panel))));
    if (plan.refusal) return (notice = plan.refusal);
    if (plan.save) {
      return askConfirm({
        ...plan.save,
        run: async () => {
          await Promise.all(pending.map(({ panel }) => editorRefs[panel.id]?.saveNow()));
          if (W.unsavedPanels(latestWs, dirtyPanels).length) return (notice = t("No se pudieron guardar todos los archivos: revisa los marcados con ●."));
          restart();
        },
      });
    }
    const run = async () => {
      clearTimeout(saveTimer);
      await invoke("state_save", { name: "workspace", json: W.serialize(ws) }).catch(() => {});
      await invoke("app_restart", { stopDaemon: plan.stopDaemon }).catch((e) => (notice = String(e)));
    };
    if (!plan.confirm) return run();
    askConfirm({ ...plan.confirm, run });
  }

  function showNextConfirm() {
    if (confirmDialog || !confirmQueue.length) return;
    confirmDialog = confirmQueue.shift();
  }

  function settleConfirm(confirmed) {
    const current = confirmDialog;
    confirmDialog = null;
    if (current) {
      if (confirmed) current.run?.();
      else current.cancel?.();
    }
    if (!confirmed) focusTick++;
    showNextConfirm();
  }

  /** To sign in again, or after capy-web restarted. What was written without a connection may be only here. */
  async function reloadPage() {
    if (connection === "stale" && (await saveWaiting())) return location.reload();
    if (!W.unsavedPanels(ws, dirtyPanels).length) return location.reload();
    askConfirm({
      message: t("Hay cambios sin guardar"),
      detail: t("Al recargar se pierde lo que escribiste sin conexión. Si tienes que iniciar sesión, puedes hacerlo en otra pestaña y volver a esta."),
      action: t("Recargar"),
      run: () => location.reload(),
    });
  }

  function askConfirm(request) {
    confirmQueue.push({
      message: request.message,
      detail: request.detail ?? "",
      action: request.action,
      secondary: request.secondary ?? null,
      run: request.run,
      cancel: request.cancel ?? null,
    });
    showNextConfirm();
  }

  /** Swaps a file panel for another view of the same file (viewer ↔ editor). */
  function reopenAs(panelId, kind) {
    const p = panelOf(panelId);
    if (!p) return;
    // Leaving a viewer for the text on purpose: the editor must not send a large JSON straight back.
    const next = makePanel(kind, kind === "editor" && p.kind !== "editor" ? { path: p.state.path, asText: true } : { path: p.state.path });
    if (p.kind === "editor") stateCache.drop(p.id);
    swapPanel(panelId, next);
  }

  /** Splits next to a panel with a new terminal in that panel's folder. */
  /** Floats a panel over the layout, or docks it back where it was in the tree. */
  function toggleFloat(p) {
    setTab((t) => {
      const floats = { ...(t.floats ?? {}) };
      if (floats[p.id]) delete floats[p.id];
      else floats[p.id] = { ...FLOAT_BOX };
      const docked = panels(t.tree).filter((x) => !floats[x.id]);
      if (!docked.length) return t;
      return { ...t, floats, focus: p.id, zoom: false };
    }, tabOf(p.id)?.id);
  }

  function splitBeside(p, dir) {
    const cwd = p.kind === "terminal" ? (p.state.cwd ?? space.cwd) : p.state.path ? p.state.path.slice(0, p.state.path.lastIndexOf("/")) || space.cwd : space.cwd;
    setWs(W.splitFocused(W.focusPanel(latestWs, tabOf(p.id).id, p.id), W.terminalPanel(cwd), dir));
  }

  async function previewInPlace(p) {
    if (dirtyPanels[p.id]) await editorRefs[p.id]?.saveNow();
    if (dirtyPanels[p.id]) return;
    reopenAs(p.id, previewFor(p.state.path));
  }

  const hasRaw = (p) => VIEWER_KINDS.includes(p.kind) && p.kind !== "pdf" && (p.kind !== "image" || extensionOf(p.state.path) === "svg");
  const homeShort = (path) => (path && home !== "/" && path.startsWith(home) ? "~" + path.slice(home.length) : path ?? "");
  const dirOf = (path) => relativeTo(space.cwd, path.slice(0, path.lastIndexOf("/")) || "/");

  function forgetEditor(p, host = null, closing = null) {
    if (p.kind === "diff") compareTexts.delete(p.id);
    if (p.kind === "browser" && hasFeature("webPanels")) invoke("browser_close", { panel: p.id }).catch(() => {});
    if (p.kind === "note") {
      const ref = editorRefs[p.id];
      if (ref) {
        ref.discard();
      } else {
        const live = allPanels()
          .filter(({ panel }) => panel.id !== p.id && !closing?.has(panel.id))
          .map(({ space: s, panel }) => ({ panel, remoteHost: s.host ?? null }));
        const token = draftTokenToClear(p, host, live);
        if (token) invoke("note_draft", { token, draft: null }).catch(() => {});
      }
      invoke("note_close", { token: p.id }).catch(() => {});
      const { [p.id]: _, ...rest } = dirtyPanels;
      dirtyPanels = rest;
      return;
    }
    if (p.kind !== "editor") return;
    editorRefs[p.id]?.discard();
    dropBackup(p.id);
    stateCache.drop(p.id);
    const { [p.id]: _, ...rest } = dirtyPanels;
    dirtyPanels = rest;
  }

  function confirmDiscard(dirty, onDiscard, onSave = null) {
    const names = dirty.map(nameOf);
    askConfirm({
      message: dirty.length === 1 ? t("«{name}» tiene cambios sin guardar", { name: names[0] }) : t("{n} archivos tienen cambios sin guardar", { n: dirty.length }),
      detail: dirty.length > 1 ? names.join("\n") : "",
      action: t("Descartar cambios"),
      secondary: onSave ? { label: t("Guardar"), run: onSave } : null,
      run: onDiscard,
    });
  }

  /** Runs `run` now, or after a confirmation if any terminal in `tree` still has an agent. */
  function confirmAgents(tree, run) {
    const prompt = closeAgentsPrompt(panels(tree).map((p) => agentOfPanel(p)?.agent).filter(Boolean));
    if (prompt) askConfirm({ ...prompt, action: t("Cerrar"), run });
    else run();
  }

  function closePanel(panelId, force = false) {
    const p = panelOf(panelId);
    if (!p) return;
    if (!force && unsaved(p) && dirtyPanels[p.id]) {
      confirmDiscard([p], () => closePanel(panelId, true), async () => {
        await editorRefs[p.id]?.saveNow();
        if (!dirtyPanels[p.id]) closePanel(panelId, true);
      });
      return;
    }
    if (!force) return confirmAgents(p, () => closePanel(panelId, true));
    killPanels(p, space.host ?? null);
    forgetEditor(p, space.host ?? null, new Set([p.id]));
    setWs(W.closePanel(latestWs, panelId).ws);
  }

  function closeTab(tabId, force = false) {
    const tb = space.tabs.find((x) => x.id === tabId);
    if (!tb) return;
    const dirty = panels(tb.tree).filter(unsaved);
    if (!force && dirty.length) {
      confirmDiscard(dirty, () => confirmAgents(tb.tree, () => closeTab(tabId, true)));
      return;
    }
    if (!force) return confirmAgents(tb.tree, () => closeTab(tabId, true));
    killPanels(tb.tree, space.host ?? null);
    const closing = new Set(panels(tb.tree).map((p) => p.id));
    panels(tb.tree).forEach((p) => forgetEditor(p, space.host ?? null, closing));
    setWs(W.closeTab(ws, tabId));
  }

  // capy's own picker for local and SSH folders: { title, action, host, home, start, run(dir) }.
  let folderPicker = $state(null);
  /** Home folder of each connected SSH host, for the picker's «~». */
  const remoteHomes = $state({});

  function pickFolder({ title, action, host = null, home: pickerHome = home, start = null }, run) {
    folderPicker = { title, action, host, home: pickerHome, start, run };
  }

  function createSpace() {
    const local = space && !space.host;
    pickFolder({ title: t("Carpeta del nuevo espacio"), action: t("Abrir"), start: local ? space.cwd : home }, (dir) =>
      setWs(W.addSpace(latestWs, spaceNameFor(dir), dir)),
    );
  }

  /** After the SSH link is up: pick the remote folder and open the space there. */
  function createRemoteSpace({ host, home: remoteHome, start }) {
    remoteHomes[host] = remoteHome;
    pickFolder({ title: t("Carpeta del espacio remoto"), action: t("Abrir"), host, home: remoteHome, start: start || remoteHome }, (dir) => {
      recentRemotes = recordRecentRemote(recentRemotes, { host, cwd: dir });
      invoke("state_save", { name: "remotes", json: JSON.stringify(recentRemotes) }).catch(() => {});
      setWs(W.addSpace(latestWs, spaceNameFor(dir, host), dir, host));
    });
  }

  function changeSpaceFolder(spaceId) {
    const target = latestWs.spaces.find((s) => s.id === spaceId);
    if (!target) return;
    const opts = { title: t("Carpeta de «{name}»", { name: target.name }), action: t("Usar"), host: target.host ?? null, start: target.cwd };
    if (target.host) opts.home = remoteHomes[target.host] ?? "/";
    pickFolder(opts, (dir) => {
      const keepName = target.name !== spaceNameFor(target.cwd, target.host);
      setWs(W.updateSpace(latestWs, spaceId, (s) => ({ ...s, cwd: dir, name: keepName ? s.name : spaceNameFor(dir, s.host), explorer: [] })));
    });
  }

  function closeSpace(spaceId, force = false) {
    const target = latestWs.spaces.find((s) => s.id === spaceId);
    if (!target) return;
    const all = target.tabs.flatMap((t) => panels(t.tree));
    const dirty = all.filter(unsaved);
    if (!force && dirty.length) return confirmDiscard(dirty, () => closeSpace(spaceId, true));
    const terminals = all.filter((p) => p.kind === "terminal" && p.state.sessionId != null).length;
    if (!force && terminals) {
      return askConfirm({
        message: t("¿Cerrar el espacio «{name}»?", { name: target.name }),
        detail: terminals === 1 ? t("Se cierra 1 terminal y los procesos que corren en ella.") : t("Se cierran {n} terminales y los procesos que corren en ellas.", { n: terminals }),
        action: t("Cerrar espacio"),
        run: () => closeSpace(spaceId, true),
      });
    }
    const closing = new Set(all.map((p) => p.id));
    target.tabs.forEach((t) => { killPanels(t.tree, target.host ?? null); panels(t.tree).forEach((p) => forgetEditor(p, target.host ?? null, closing)); });
    const nextWs = W.removeSpace(latestWs, spaceId, home);
    setWs(nextWs);
    delete gitModels[spaceId];
    const host = target.host ?? null;
    const lastOnHost = !nextWs.spaces.some((s) => s.host === host);
    // Queued behind any save of this Space still in flight, so that save cannot recreate it.
    queueSpaceSync(async () => {
      if (hostReady(host)) await deleteOnHost(host, spaceId);
      else {
        pendingDeletes = { ...pendingDeletes, [host]: [...new Set([...(pendingDeletes[host] ?? []), spaceId])] };
        forgetSynced(spaceId);
        saveSpaceSync();
      }
      if (host && lastOnHost) invoke("ssh_disconnect", { host }).catch(() => {});
    });
  }

  function savePaletteState(next) {
    paletteState = next;
    invoke("state_save", { name: "palette", json: JSON.stringify(next) });
  }

  function runCommand(id) {
    savePaletteState({ ...paletteState, commandMru: touch(paletteState.commandMru, id, MAX_COMMAND_MRU) });
    commands.run(id);
  }

  /** Folder of the last focused terminal of each Space, for Changes in "follow the terminal" mode. Not persisted. */
  let followDirs = $state({});
  const shownGit = $derived(shownRepo(gitStatuses, { follow: spUi.gitFollow, terminalDir: space ? (followDirs[space.id] ?? null) : null, preferredRoot: space?.activeGitRepo ?? null }));
  const gitStatus = $derived(shownGit.status);

  /** Reads the focused terminal's live folder (it follows `cd`); a change refreshes Changes and re-roots Files. Editors keep the last one. */
  async function trackTerminalDir() {
    if (spUi.gitFollow !== "terminal" || !space || !tab) return;
    const p = findPanel(tab.tree, tab.focus);
    if (p?.kind !== "terminal" || p.state.sessionId == null) return;
    const spaceId = space.id;
    const dir = await invoke("term_cwd", { host: space.host ?? null, id: p.state.sessionId }).catch(() => null);
    if (!dir || followDirs[spaceId] === dir) return;
    followDirs = { ...followDirs, [spaceId]: dir };
    refreshGit(0);
  }

  const filesRoot = $derived(space ? explorerRoot({ follow: spUi.gitFollow, terminalDir: followDirs[space.id] ?? null, spaceCwd: space.cwd }) : null);
  const filesFollowing = $derived(!!space && filesRoot !== space.cwd);

  /** The last folder of each Space, kept until the repository of the next one is known: each change reads the skills again. */
  const lastSkillsFolders = {};
  const skillsFolder = $derived.by(() => {
    if (!space) return null;
    // A repository that holds it may not be its own: there can be another one inside.
    const isKnown = !filesFollowing || gitFolders.includes(filesRoot);
    if (!isKnown) return lastSkillsFolders[space.id] ?? space.cwd;
    return (lastSkillsFolders[space.id] = skillsRoot({ dir: filesRoot, spaceCwd: space.cwd, repoRoot: repoForDir(gitStatuses, filesRoot)?.root }));
  });

  const placeOfFolder = (dir) => folderPlace(dir, { home: space.host ? remoteHomes[space.host] : home, repo: repoForDir(gitStatuses, dir) });
  /** The folder that the left side bar is about, and its branch. The boards are of the whole Space. */
  const leftPlace = $derived.by(() => {
    if (!space || leftView === "boards") return null;
    const dir = { explorer: filesRoot, skills: skillsFolder }[leftView] ?? space.cwd;
    return placeOfFolder(dir);
  });
  /** What the title of the left side bar offers. The search is of the explorer: its magnifier opens it. */
  const leftViews = $derived.by(() => {
    const why = space?.host ? t("Solo en los espacios de esta máquina") : null;
    const view = (id, icon, label, run, more = {}) => ({ id, icon, label, run, choice: true, active: leftView === id, ...more });
    return [
      view("explorer", "files", t("Explorador"), () => showLeftView("explorer"), { active: leftView === "explorer" || leftView === "search" }),
      view("skills", "skills", t("Skills y agentes"), showSkills),
      view("boards", "board", t("Tableros"), showBoards, { why }),
      { id: "memory", icon: "archive", label: t("Memoria del espacio"), why, separated: true, run: () => openMemory() },
      { id: "history", icon: "activity", label: t("Ver histórico"), why, run: openActivity },
    ];
  });

  /** One toggle for Changes, Files and Skills: all follow the focused terminal, or all show the Space. */
  function toggleFollowTerminal() {
    const on = spUi.gitFollow !== "terminal";
    setSpaceUi({ gitFollow: on ? "terminal" : "space" });
    refreshGit(0);
    if (on) trackTerminalDir();
  }

  $effect(() => {
    void tab?.focus;
    if (spUi.gitFollow === "terminal") trackTerminalDir();
  });

  const isSkillsPanelShown = $derived([mainTab, sideVisible ? sideTab : null].some((one) => one && panelsInView(one).some((p) => p.kind === "skills")));
  // A `cd` changes no file, so nothing else would notice it: poll while Changes, the left side bar or a panel of skills is open and following.
  $effect(() => {
    if (!((gitVisible || explorerVisible || isSkillsPanelShown) && spUi.gitFollow === "terminal")) return;
    const timer = setInterval(() => { if (!document.hidden) trackTerminalDir(); }, FOLLOW_TERMINAL_POLL_MS);
    return () => clearInterval(timer);
  });
  const gitColors = $derived(fileDecorations(gitStatuses));
  let loadedPlugins = $state.raw([]);
  /** Pet kinds from plugins (kind → spec) and the user's pets (.docs/domain-model.md §6). */
  let petKinds = $state.raw(new Map());
  /** The kinds as drawn: `pets.size` makes every pet bigger or smaller. */
  const drawnKinds = $derived(resizePets(petKinds, settings["pets.size"]));
  let pets = $state.raw([]);
  let petsSaveTimer;
  /** Tilesets from plugins, the tile world (one grid over the whole window, for every space) and build mode. */
  let tilesets = $state.raw([]);
  /** The stored world, laid out for `worldBase.ref`; what is drawn is its projection on the window's size. */
  let worldBase = $state.raw(emptyWorld());
  let windowW = $state(0);
  let windowH = $state(0);
  let windowEl = $state();
  let mainEl = $state();
  /** The world is re-projected only when the grid changes (a whole cell), not on every pixel of a resize. */
  // pets.size grows the tiles too: the world keeps its cells, each drawn GRID × tileScale px.
  const tileScale = $derived(settings["pets.size"]);
  const area = $derived(worldArea(windowW, windowH, tileScale));
  const world = $derived(project(worldBase, area));
  let building = $state(false);
  let worldSaveTimer;
  const solidTiles = $derived(new Set(tilesets.flatMap((s) => s.tiles.filter((tile) => tile.solid).map((tile) => tile.kind))));
  const platforms = $derived(scaleSpots(tileFloors(world, (kind) => solidTiles.has(kind)), tileScale));
  /** Food tile kind → its category (null: any pet eats it). */
  const foodTiles = $derived(new Map(tilesets.flatMap((s) => s.tiles.filter((tile) => tile.food).map((tile) => [tile.kind, tile.category]))));
  const food = $derived(scaleSpots(foodSpots(world, (kind) => foodTiles.get(kind)), tileScale));
  /** Water (its surface is a floor only swimmers go into) and resting tiles (cushions, baskets). */
  const liquidTiles = $derived(new Set(tilesets.flatMap((s) => s.tiles.filter((tile) => tile.liquid).map((tile) => tile.kind))));
  const restTiles = $derived(new Set(tilesets.flatMap((s) => s.tiles.filter((tile) => tile.rest).map((tile) => tile.kind))));
  const petFloors = $derived([...platforms, ...scaleSpots(liquidFloors(world, (kind) => liquidTiles.has(kind)), tileScale)]);
  const rest = $derived(scaleSpots(restSpots(world, (kind) => restTiles.has(kind)), tileScale));
  /** Petting mode: rubbing a pet pets it (`Esc` leaves). */
  let petting = $state(false);

  /** The agent each linked pet follows (its terminal must still be open), and that agent's state. */
  const petAgents = $derived(Object.fromEntries(pets.flatMap((p) => {
    const entry = linkedEntry(p.link, agentEntries);
    return entry ? [[p.id, entry]] : [];
  })));
  const petMoods = $derived(Object.fromEntries(Object.entries(petAgents).map(([id, e]) => [id, e.state])));
  const petAgentNames = $derived(Object.fromEntries(Object.entries(petAgents).map(([id, e]) => [id, e.agent])));

  /** The last `capy pet` effect for the pet layer; `n` makes a repeated one count again. */
  let petCue = $state.raw(null);
  let petCueSeq = 0;

  /** The local terminal panel running `sessionId`, so a link made from the CLI survives a new session id. */
  function localPanelOf(sessionId) {
    for (const { space: s, panel: p } of allPanels()) if (!s.host && p.kind === "terminal" && p.state.sessionId === sessionId) return p.id;
    return null;
  }

  /** `capy pet …` from ui.sock (.docs/domain-model.md §6): runs it and sends the reply back to the CLI. */
  function onPetControl({ id, request }) {
    const kindName = (kind) => petKinds.get(kind)?.name ?? kind;
    const usable = settings["pets.enabled"] && petKinds.size;
    const here = request?.session != null ? { ...request, panelId: localPanelOf(request.session) } : request;
    const result = usable ? handlePetRequest(pets, kindName, here) : { reply: { ok: false, message: "pets are turned off in capy", pets: [] } };
    if (result.pets) {
      setPets(result.pets);
    }
    if (result.effect) petCue = { ...result.effect, n: ++petCueSeq };
    invoke("pet_control_reply", { id, reply: result.reply }).catch(() => {});
  }

  /**
   * What agents left through `capy ui` or MCP (.docs/domain-model.md §7): the tab each caller got,
   * when each last notified, the files marked and the progress and report of each local terminal.
   */
  let controlShown = {};
  let controlNotified = {};
  let controlMarks = $state.raw([]);
  let controlProgress = $state.raw({});
  let controlReports = $state.raw({});
  /** The question each terminal asked in this window; forgotten when its agent leaves. */
  let controlAsked = $state.raw({});
  let controlNotice = $state.raw(null);
  let controlNoticeTimer;
  let controlFocusedAt;
  let controlDocks = {};
  /** Terminals whose agent asked to use the web. */
  const webAgents = new Set();
  /**
   * An agent moved the view: no panel takes the keyboard until the user clicks or uses a shortcut,
   * so what they were typing never lands (or runs) in a terminal they did not choose.
   */
  let keyboardHeld = $state(false);
  const releaseKeyboard = () => (keyboardHeld = false);
  const CONTROL_NOTICE_MS = 8000;

  const controlNoticeText = ({ kind, text, from }) => {
    if (kind === "message") return `${from}: ${text}`;
    if (kind === "web") return t("Un agente pide usar la web: {what} · Ver", { what: text });
    if (kind === "question") return t("Un agente te pregunta: {what} · Ver", { what: text });
    if (kind === "focus") return t("Un agente te trajo a {what} · clic para escribir", { what: text });
    return kind === "terminal" ? t("Un agente preparó una terminal: {what} · Ver", { what: text }) : t("Un agente te muestra {what} · Ver", { what: text });
  };

  function showControlNotice(next) {
    if (next.kind === "message") tellNotice({ kind: "message", title: next.from, text: next.text, tab: next.tabId });
    if (next.kind === "question") tellQuestion(next.text, next.tabId);
    clearTimeout(controlNoticeTimer);
    controlNotice = next;
    controlNoticeTimer = setTimeout(() => (controlNotice = null), CONTROL_NOTICE_MS);
    // The summary, unlike the body, is never read as markup.
    if (next.kind === "message" && !document.hasFocus()) invoke("notify_desktop", { title: next.text, body: "capy" }).catch(() => {});
  }

  function openControlNotice() {
    const { tabId } = controlNotice;
    controlNotice = null;
    setWs(W.selectTab(latestWs, tabId));
    focusTick++;
  }

  /** Forgets what closed terminals left. */
  function pruneControl() {
    if (!webAgents.size && !controlMarks.length && !Object.keys(controlProgress).length && !Object.keys(controlReports).length && !Object.keys(controlDocks).length) return;
    const live = new Set(latestWs.spaces.filter((s) => !s.host).flatMap((s) => s.tabs.flatMap((tb) => panels(tb.tree).map((p) => p.state.sessionId))));
    // Another terminal may get the same number one day: the permission must not wait for it.
    for (const id of [...webAgents].filter((id) => !live.has(id))) {
      webAgents.delete(id);
      invoke("browser_agent_allow", { profile: agentProfile(id), allowed: false }).catch(() => {});
    }
    const kept = pruneOwners({ marks: controlMarks, progress: controlProgress, docks: controlDocks, reports: controlReports }, live);
    controlMarks = kept.marks;
    controlProgress = kept.progress;
    controlReports = kept.reports;
    controlDocks = kept.docks;
  }

  /** What the user did with the question of a terminal in another window, which this one learns late. */
  async function readAnswer(terminal) {
    const asked = questionOf(latestWs, terminal);
    if (!asked) return;
    const owner = latestWs.spaces.find((s) => s.tabs.some((tab) => tab.id === asked.tab.id));
    // The queue may be waiting for another machine, and the agent waits for its reply.
    await Promise.race([queueSpaceSync(() => pullSpace(owner.id)), new Promise((resolve) => setTimeout(resolve, 1000))]);
  }

  async function onUiControl({ id, request }) {
    if (request.command === "ask" && latestWs) await readAnswer(request.session);
    if (request.command === "note") {
      const { path, title, text } = request.args;
      try {
        const { writeMarkdownNote } = await import("@/notes/markdownNote.js");
        await writeMarkdownNote({ path, title, markdown: text });
      } catch (e) {
        return invoke("ui_control_reply", { id, reply: { ok: false, message: String(e?.message ?? e), data: null } }).catch(() => {});
      }
    }
    if (request.command === "board-components") request.components = (await import("@/boards/document.js")).componentsText();
    const result = latestWs
      ? handleControl({
          ws: latestWs, isCompact: view.compact, request, now: Date.now(),
          agentEntries: agentListEntries, agentOf: (host, sessionId) => { const a = agentStates[sessionKey(host, sessionId)]; return a?.agent ? a : null; },
          labelFor, isUnsaved: unsaved, viewerFor, previewFor, paletteCommands: commands.list(),
          shown: controlShown, notified: controlNotified, marks: controlMarks, progress: controlProgress, reports: controlReports, focusedAt: controlFocusedAt, docks: controlDocks,
          boardReportOf: (panelId, id) => boards.reportOf(panelId, id),
          screen: { width: innerWidth, height: innerHeight, scale: devicePixelRatio, visible: document.visibilityState === "visible" },
          busy: Boolean(palette || confirmDialog || folderPicker || browserDialog || sshConnectOpen || webServeOpen || exposeTarget || handoff || moves.length),
        })
      : { reply: { ok: false, message: "capy is still starting", data: null } };
    if (result.replaced) stateCache.drop(result.replaced);
    if (result.shown) controlShown = result.shown;
    if (result.notified) controlNotified = result.notified;
    if (request.web && result.reply.ok) webAgents.add(request.session);
    if (result.docks) controlDocks = result.docks;
    if (result.marks) controlMarks = result.marks;
    if (result.progress) controlProgress = result.progress;
    if (result.reports) controlReports = result.reports;
    if (result.board) boards.allow(result.board);
    if (result.asked && result.notice?.kind !== "question" && !document.hasFocus()) tellQuestion(request.args.question, result.reply.data?.tab);
    if (result.asked) controlAsked = { ...controlAsked, [result.asked.terminal]: result.asked.id };
    if (result.focusedAt !== undefined) {
      controlFocusedAt = result.focusedAt;
      keyboardHeld = true;
      const typing = document.activeElement;
      if (typing?.closest(".cm-editor, [data-terminal-input]")) typing.blur();
    }
    if (result.ws) setWs(result.ws);
    if (result.reveal) editorRefs[result.reveal.panelId]?.gotoPosition(result.reveal.line, result.reveal.col, { focus: false, end: result.reveal.end });
    if (result.runCommand) commands.run(result.runCommand, { keepFocus: true });
    if (result.load && !W.isTabShown(latestWs, result.load.tabId, view.compact)) loadBehind(result.load);
    // Who pressed a file in a board sees it open.
    if (result.notice && !(request.from && W.isTabShown(latestWs, result.notice.tabId, view.compact))) showControlNotice(result.notice);
    if (id !== null) invoke("ui_control_reply", { id, reply: result.reply }).catch(() => {});
    return result.reply.ok;
  }

  /** A click inside a board, which the page does not see: its panel gets the focus. */
  function focusBoard(panelId) {
    releaseKeyboard();
    palette = null;
    // When the board gives the keyboard back, what the user types must not go on to a terminal.
    document.activeElement?.blur();
    const owner = tabOf(panelId);
    if (owner) takeKeyboard({ id: panelId }, owner);
  }

  function zoomBoard(panelId, steps) {
    const panel = panelOf(panelId);
    if (panel) zoomPanel(panel, steps);
  }

  /** `capy-file` of a board: the same as if its agent ran `capy ui open`. */
  async function openFromBoard(panelId, { path, line, end }) {
    const place = latestWs && allPanels().find(({ panel }) => panel.id === panelId);
    if (!place) return;
    // The user reads nothing the board wrote; the reason goes to its agent.
    const args = await invoke("board_file", { path, line, end, folder: place.space.cwd }).catch((e) => void boards.note(panelId, `capy-file: ${e?.message ?? e}`));
    const isOpen = args && (await onUiControl({ id: null, request: { command: "open", from: panelId, args, session: place.panel.state.terminal, space: place.space.id, cwd: place.space.cwd } }));
    if (isOpen) return;
    hint(t("El tablero pidió un archivo que no se puede abrir"));
  }

  /** Loads the page of an agent whose panel is not in view: the panel takes it over when it is shown. */
  async function loadBehind({ panel, url, browser, profile }) {
    const viewer = crypto.randomUUID();
    const size = { width: 1280, height: 800, scale: 1 };
    await invoke("browser_open", { panel, browser, profile, url, viewer, size, events: new Channel() }).catch((e) => (notice = String(e)));
    invoke("browser_hide", { panel, viewer }).catch(() => {});
  }

  /** Picks the agent terminal a pet follows: it walks while the agent works and calls you when it waits. */
  function pickAgentFor(id) {
    if (!agentEntries.length) return (notice = t("No hay ninguna terminal con un agente"));
    palette = {
      initial: "",
      picker: {
        placeholder: t("Elige el agente que va a seguir la mascota"),
        items: agentEntries.map((e) => ({ label: `${e.agent} — ${e.label}`, detail: e.space, key: e.key })),
        onPick: (item) => {
          const entry = agentEntries.find((e) => e.key === item.key);
          if (entry) setPets(linkPet(pets, id, { host: entry.host, sessionId: entry.sessionId, panelId: entry.panelId }));
        },
      },
    };
  }

  // Petting mode lives in the pet layer: when the layer goes away (pets hidden, plugin off), so does the mode.
  $effect(() => {
    if (petting && !(settings["pets.enabled"] && petKinds.size)) petting = false;
  });

  function togglePetting() {
    if (!petting && !pets.length) return (notice = t("No hay mascotas"));
    petting = !petting;
    if (petting) {
      building = false;
      if (!settings["pets.enabled"]) setSetting("pets.enabled", true);
    } else focusTick++;
  }

  /** A pet finished eating: the food tile goes away, unless it was repainted meanwhile. */
  function eatFood({ c, r }) {
    if (!foodTiles.has(world.tiles.get(`${c},${r}`))) return;
    storeWorld(eraseDrawn(worldBase, area, { c, r }));
  }

  let worldHistory = $state.raw(emptyHistory());
  /** Prebuilt structures from plugins and the user's saved ones (`pets-structures.json`). */
  let pluginBuilt = $state.raw([]);
  let userStructures = $state.raw([]);
  const structures = $derived([...pluginBuilt, ...userStructures.map((s) => ({ ...s, user: true }))]);

  function setUserStructures(list) {
    userStructures = list;
    invoke("state_save", { name: "pets-structures", json: serializeStructures(list) }).catch((e) => (notice = String(e)));
  }

  function saveStructure(name, structure) {
    if (userStructures.length >= 50) return (notice = t("Máximo {n} estructuras", { n: 50 }));
    setUserStructures([...userStructures, { id: `user-${Date.now().toString(36)}`, name, ...structure }]);
    notice = t("Estructura «{name}» guardada", { name });
  }

  function deleteStructure(structure) {
    askConfirm({
      message: t("¿Borrar la estructura «{name}»?", { name: structure.name }),
      detail: t("Lo que ya colocaste no cambia. No se puede deshacer."),
      action: t("Borrar"),
      run: () => setUserStructures(userStructures.filter((s) => s.id !== structure.id)),
    });
  }

  /** Build-mode edits (a stroke, a zone move, delete all) are recorded once, before they change the world. */
  const recordWorld = () => (worldHistory = record(worldHistory, worldBase));

  /** Undo and redo go back to stored worlds, so they land right at any window size. */
  function stepWorld(move) {
    const result = move(worldHistory, worldBase);
    if (!result) return;
    worldHistory = result.history;
    storeWorld(result.world);
  }

  /** An edit is made on the world as drawn now, so it becomes the stored layout for this size. */
  const setWorld = (next) => storeWorld({ tiles: next.tiles, ref: windowW && windowH ? area : null });

  function storeWorld(base) {
    worldBase = base;
    clearTimeout(worldSaveTimer);
    worldSaveTimer = setTimeout(() => invoke("state_save", { name: "pets-world", json: serializeWorld(worldBase) }), SAVE_DEBOUNCE_MS);
  }

  // A v1 world was laid out on the panel area: move it onto the window grid once, where it was drawn.
  $effect(() => {
    if (worldBase.ref || !worldBase.tiles.size || !mainEl || !windowEl || !windowW || !windowH) return;
    const main = mainEl.getBoundingClientRect();
    const root = windowEl.getBoundingClientRect();
    storeWorld(migrateWorld(worldBase, { x: (main.left - root.left) / tileScale, y: (main.top - root.top) / tileScale }, area));
  });

  function toggleBuild() {
    if (!tilesets.length) return (notice = t("No hay tiles: el plugin «pets» está desactivado"));
    building = !building;
    if (building) petting = false;
    if (building && !settings["pets.enabled"]) setSetting("pets.enabled", true);
    if (!building) focusTick++;
  }

  function clearWorld() {
    askConfirm({
      message: t("¿Borrar todas las construcciones?"),
      detail: t("Se quitan todos los tiles de las mascotas. No se puede deshacer."),
      action: t("Borrar todo"),
      run: () => {
        recordWorld();
        setWorld(emptyWorld());
      },
    });
  }

  function removeBuilds() {
    if (!worldBase.tiles.size) return (notice = t("No hay construcciones"));
    clearWorld();
  }

  function pickPetToRemove() {
    if (!pets.length) return (notice = t("No hay mascotas"));
    palette = {
      initial: "",
      picker: {
        placeholder: t("Elige la mascota que quieres quitar"),
        items: removeLabels(pets, (kind) => petKinds.get(kind)?.name ?? kind).map((label, i) => ({ label, key: pets[i].id })),
        onPick: (item) => setPets(removePet(pets, item.key)),
      },
    };
  }

  function removeEverything() {
    askConfirm({
      message: t("¿Quitar todas las mascotas y borrar las construcciones?"),
      detail: t("Se quitan las mascotas y todos los tiles. Las estructuras guardadas se conservan."),
      action: t("Quitar todo"),
      run: () => {
        setPets([]);
        recordWorld();
        setWorld(emptyWorld());
        building = false;
      },
    });
  }

  function setPets(next) {
    pets = next;
    clearTimeout(petsSaveTimer);
    petsSaveTimer = setTimeout(() => invoke("state_save", { name: "pets", json: serializePets(pets) }), SAVE_DEBOUNCE_MS);
  }

  function pickPet() {
    if (!petKinds.size) return (notice = t("No hay mascotas: el plugin «pets» está desactivado"));
    if (pets.length >= MAX_PETS) return (notice = t("Máximo {n} mascotas", { n: MAX_PETS }));
    palette = {
      initial: "",
      picker: {
        placeholder: t("Elige una mascota"),
        items: [...petKinds.values()].map((k) => ({ label: k.name, key: k.kind })),
        onPick: (item) => namePet(item.key, item.label),
      },
    };
  }

  /** Second step of «add»: type a name, or Enter on an empty field to keep the kind's name. */
  function namePet(kind, kindName) {
    palette = {
      initial: "",
      picker: {
        placeholder: t("Nombre para {kind} (Enter para dejarla sin nombre)", { kind: kindName }),
        items: [],
        typed: (query) => {
          const name = typedName(query);
          return name
            ? { label: t("Llamarla «{name}»", { name }), detail: kindName, name }
            : { label: t("Sin nombre"), detail: kindName, name: null };
        },
        onPick: (item) => {
          setPets(addPet(pets, { id: crypto.randomUUID(), kind, name: item.name, x: 40 + Math.random() * 240, y: 0 }));
          if (!settings["pets.enabled"]) setSetting("pets.enabled", true);
        },
      },
    };
  }
  let pluginHeaders = $state({});
  const headerHandles = new Map();
  const pluginHooks = {
    activeHost: () => (latestWs ? (W.activeSpace(latestWs)?.host ?? null) : null),
    notice: (text) => (notice = text),
    confirm: ({ message, detail = "", action = "Aceptar" }) => new Promise((resolve) => askConfirm({ message, detail, action, run: () => resolve(true), cancel: () => resolve(false) })),
    openTerminal: ({ command, cwd, name }) => runInTerminal({ kind: "alias", command, name, place: "split", keepOpen: true, cwd }),
    openWebLauncher: (url) => (browserDialog = { url }),
    openWebPanel: (url) => {
      if (!hasFeature("webPanels")) return false;
      openWebPanel({ url });
      return true;
    },
    // Desktop only (asked when used: in capy-web the features arrive with the hello).
    canExpose: () => hasFeature("desktopApps"),
    openExpose: (target) => hasFeature("desktopApps") && (exposeTarget = target),
    exposedPorts: () => invoke("port_expose_list").catch(() => []),
  };
  const openInCode = (path) => invoke("open_in_vscode", { path }).catch((e) => (notice = String(e)));
  function headerFor(key) {
    if (!headerHandles.has(key)) {
      const patch = (change) => (pluginHeaders = { ...pluginHeaders, [key]: { ...pluginHeaders[key], ...change } });
      headerHandles.set(key, { setBadge: (badge) => patch({ badge }), setActions: (actions) => patch({ actions }) });
    }
    return headerHandles.get(key);
  }
  const hasRemoteSpaces = $derived(Boolean(ws?.spaces.some((s) => s.host)));
  const navSections = $derived([
    {
      key: "agents",
      title: t("Agentes"),
      badge: `(${agentListEntries.length})`,
      actions: [{ icon: "chat", title: t("Abrir el chat de los agentes"), label: unreadChat.count ? String(unreadChat.count) : "", active: unreadChat.count > 0, run: () => openChat() }],
    },
    ...pluginSections(loadedPlugins).map((s) => ({
      ...s,
      badge: pluginHeaders[s.key]?.badge ?? "",
      actions: pluginHeaders[s.key]?.actions ?? [],
      source: pluginSource(s.plugin, space?.host, hasRemoteSpaces),
    })),
  ]);
  const openWebServe = (isPhone) => { webServePhone = isPhone; webServeOpen = true; };
  const webMenu = $derived(hasFeature("desktopApps") ? [
    { id: "browser", icon: "globe", label: t("Abrir en un navegador"), run: () => openWebServe(false) },
    ...(settings["web.access"] ? [{ id: "phone", icon: "qr", label: t("Conectar un teléfono (QR)"), run: () => openWebServe(true) }] : []),
  ] : []);
  function patchNavSection(key, patch) {
    const sections = ui.nav.sections ?? {};
    saveUi({ ...ui, nav: { ...ui.nav, sections: { ...sections, [key]: { ...sections[key], ...patch } } } });
  }

  function runInTerminal(entry) {
    if (entry.kind !== "alias" && entry.kind !== "agent") savePaletteState({ ...paletteState, recentRuns: touch(paletteState.recentRuns, entry.command, MAX_RECENT_RUNS) });
    const p = W.terminalPanel(entry.cwd ?? space.cwd);
    p.state.run = entry.command;
    p.state.keepOpen = entry.keepOpen;
    if (entry.place === "tab") {
      setWs(W.addTab(ws, { ...W.newTab(space.cwd), tree: p, focus: p.id, title: entry.name }));
      return;
    }
    openBeside(p, { right: "row", down: "column" }[entry.place]);
  }

  function switchTo(entry) {
    if (entry.kind === "space") setWs(W.selectSpace(ws, entry.spaceId));
    else setWs(W.selectTab(ws, entry.id));
  }

  function saveUi(next) {
    ui = next;
    invoke("state_save", { name: "ui", json: JSON.stringify(next) });
  }

  function setSpaceUi(patch) {
    if (!latestWs || !space) return;
    setWs(W.updateSpaceUi(latestWs, space.id, patch, ui));
  }

  /** Shows or hides the side bar; hidden, its terminals go on and the keyboard returns to the tab. */
  function toggleSide({ keepFocus = false } = {}) {
    if (!sideTab) return (notice = t("No hay nada fijado. Para fijar un panel, usa «Mover a…» en su menú."));
    if (!sideVisible) {
      if (view.compact) setWs(W.selectTab(latestWs, sideTab.id));
      else setSpaceUi({ sideOpen: true });
    } else {
      if (!view.compact) setSpaceUi({ sideOpen: false });
      setWs(W.selectTab(latestWs, mainTab.id));
    }
    if (!keepFocus) focusTick++;
  }

  /** At the edge of a tab, moving the focus goes on to the side bar, and back. */
  function focusAcross(dir) {
    if (!sideVisible || view.compact) return;
    if (dir === "right" && !isSideFocused) setWs(W.selectTab(latestWs, sideTab.id));
    if (dir === "left" && isSideFocused) setWs(W.selectTab(latestWs, mainTab.id));
  }

  function openTerminalAt(dir) {
    const p = W.terminalPanel(dir);
    openBeside(p);
  }

  async function applyTheme() {
    if (!settings.theme) {
      applyThemeVars({});
      setLightIcons(false);
      tokenColors = [];
      document.documentElement.dataset.light = "";
      themeLabel = null;
    } else {
      try {
        const theme = await invoke("theme_load", { value: settings.theme });
        const { vars, light } = themeToCss(theme);
        tokenColors = theme.tokenColors ?? [];
        document.documentElement.dataset.light = light ? "1" : "";
        applyThemeVars(vars);
        setLightIcons(light);
        themeLabel = theme.name ?? settings.theme;
      } catch (e) {
        notice = String(e);
      }
    }
    applySettings(settings);
    themeTick++;
    if (boardModule) import("@/boards/document.js").then(({ fontFaces, fontFamilies, themeCss }) => boards.theme(themeCss(), fontFaces(), String(fontFamilies())));
  }

  async function loadSettings() {
    try {
      const text = await invoke("config_read", { name: "settings" });
      settings = parseSettings(text);
      // Labels are resolved once at startup, so a language change reloads the window; terminals
      // live in capyd and the layout is saved, so nothing is lost.
      if (resolveLang(settings["ui.language"]) !== getLang()) return location.reload();
      if (hasFeature("window") && settings["ui.appIcon"] !== appliedIcon) {
        appliedIcon = settings["ui.appIcon"];
        invoke("app_icon_apply", { name: appliedIcon }).catch((e) => (notice = String(e)));
      }
    } catch (e) {
      notice = t("settings.json inválido: {error}", { error: e });
    }
    await applyTheme();
  }

  async function pickTheme() {
    const themes = await invoke("theme_list");
    palette = {
      initial: "",
      picker: {
        placeholder: themes.length ? t("Tema de VS Code instalado o de ~/.config/capy/themes") : t("No hay temas: instala uno en VS Code o copia su JSON a ~/.config/capy/themes"),
        items: [{ label: t("Dark (por defecto)"), key: "" }, ...themes.map((t) => ({ label: t, key: t, active: t === settings.theme }))],
        onPick: async (item) => {
          try {
            await invoke("config_set_key", { name: "settings", key: "theme", value: item.key || null });
          } catch (e) {
            settings = { ...settings, theme: item.key || null };
            await applyTheme();
            notice = t("{error}. Tema aplicado solo en esta sesión.", { error: e });
          }
        },
      },
    };
  }

  async function setSetting(key, value) {
    try {
      await invoke("config_set_key", { name: "settings", key, value });
    } catch (e) {
      settings = { ...settings, [key]: value ?? DEFAULT_SETTINGS[key] };
      applySettings(settings);
      notice = t("{error}. Cambio aplicado solo en esta sesión.", { error: e });
    }
  }

  const loadSettingsPanel = () => import("@/settings/SettingsPanel.svelte");

  /** Opens the visual settings in its own tab, reusing it if it is already open. */
  function openSettings() {
    for (const tb of space.tabs) {
      const found = panels(tb.tree).find((p) => p.kind === "settings");
      if (found) return goToPanel(tb.id, found.id);
    }
    const p = makePanel("settings", {});
    setWs(W.addTab(latestWs, { ...W.newTab(space.cwd), tree: p, focus: p.id }));
  }

  /** Opens a config file as JSON; from the settings panel it takes that panel's place. */
  async function openConfigJson(name, fromPanelId = null) {
    const dir = await invoke("config_dir_path");
    const existing = await invoke("config_read", { name }).catch(() => null);
    // Writing a no-op removal creates the file as "{}" so the editor has something to open.
    if (existing == null) await invoke("config_set_key", { name, key: "$schema", value: null }).catch((e) => (notice = String(e)));
    const path = `${dir}/${name}.json`;
    if (!fromPanelId) return openFile(path, null, { as: "editor" });
    const next = makePanel("editor", { path });
    setTab((x) => ({ ...x, tree: replacePanel(x.tree, fromPanelId, next), focus: next.id, title: x.title === "Ajustes" || x.title === t("Ajustes") ? null : x.title }), tabOf(fromPanelId)?.id);
  }

  async function pickFont(key, monospace) {
    const system = hasFeature("desktopApps") ? await invoke("font_list", { monospace }).catch((e) => { notice = String(e); return []; }) : [];
    const fonts = withBundledFonts(system);
    palette = {
      initial: "",
      picker: {
        placeholder: monospace ? t("Fuente monoespaciada (las incluidas en capy van primero)") : t("Fuente de la interfaz (las incluidas en capy van primero)"),
        items: [{ label: t("Por defecto"), key: "" }, ...fonts.map((f) => ({ label: f, key: f, active: f === settings[key] }))],
        onPick: (item) => setSetting(key, item.key || null),
      },
    };
  }

  function openPalette(initial) {
    palette = palette?.initial === initial ? null : { initial };
  }

  function registerCommands() {
    commands.register("palette.open", t("Paleta: comandos"), () => openPalette(""));
    commands.register("app.checkUpdates", t("capy: buscar actualizaciones"), () => checkUpdates(true));
    commands.register("app.restart", t("capy: reiniciar"), restart);
    commands.register("palette.switch", t("Paleta: cambiar de espacio o pestaña"), () => openPalette("@"));
    commands.register("palette.run", t("Paleta: ejecutar comando"), () => openPalette(">"));
    commands.register("palette.files", t("Ir a archivo…"), () => (palette = palette?.filesOnly ? null : { initial: "", filesOnly: true }));
    commands.register("editor.save", t("Archivo: guardar"), () => editorRefs[tab.focus]?.saveNow());
    commands.register("editor.saveAll", t("Archivo: guardar todos"), () => Object.entries(editorRefs).forEach(([id, ref]) => dirtyPanels[id] && ref?.saveNow()));
    commands.register("editor.revealInExplorer", t("Archivo: mostrar en el explorador"), () => {
      const p = findPanel(tab.tree, tab.focus);
      if (p?.kind === "editor") explorer?.reveal(p.state.path);
    });
    commands.register("sidebar.left.toggle", t("Explorador: mostrar/ocultar"), () => {
      if (view.compact) {
        if (drawer === "files") return (drawer = null);
        return showLeftView("explorer");
      }
      if (spUi.mode === "editor") {
        if (spUi.leftView !== "explorer") setSpaceUi({ leftView: "explorer" });
        else notice = t("En modo Editor el explorador siempre está visible. Cambia a modo Normal para ocultarlo.");
        return;
      }
      const showing = spUi.filesOpen && spUi.leftView === "explorer";
      setSpaceUi({ filesOpen: !showing, leftView: "explorer" });
    });
    commands.register("mode.toggle", t("Modo Editor: activar/desactivar"), () => setSpaceUi({ mode: spUi.mode === "editor" ? "normal" : "editor", leftView: "explorer" }));
    commands.register("nav.toggle", t("Barra lateral: mostrar/ocultar espacios"), () => {
      if (view.compact) return (drawer = drawer === "nav" ? null : "nav");
      saveUi({ ...ui, nav: { ...ui.nav, open: !ui.nav.open } });
    });
    commands.register("config.openSettings", t("Ajustes: abrir"), openSettings);
    commands.register("config.openSettingsJson", t("Ajustes: abrir settings.json"), () => openConfigJson("settings"));
    commands.register("sidebar.right.toggle", t("Git: mostrar/ocultar cambios"), ({ keepFocus = false } = {}) => {
      const nextOpen = !gitVisible;
      if (view.compact) drawer = nextOpen ? "git" : null;
      else setSpaceUi({ gitOpen: nextOpen });
      if (nextOpen) refreshGit(0);
      else if (!keepFocus) focusTick++;
    });
    commands.register("sidebar.pinned.toggle", t("Espacio: mostrar u ocultar la barra fijada"), toggleSide);
    commands.register("git.refresh", t("Git: actualizar"), () => refreshGit(0));
    commands.register("git.openInVSCode", t("Git: abrir en VS Code"), () => openInCode(gitStatus?.root ?? space.cwd));
    commands.register("space.openInVSCode", t("Espacio: abrir en VS Code"), () => openInCode(space.cwd));
    commands.register("browser.open", t("Panel web: abrir una página…"), () => (browserDialog = { url: "" }));
    commands.register("browser.edit", t("Panel web: editar o borrar…"), () => (browserDialog = { url: "" }));
    commands.register("web.serve", t("capy-web: abrir esta máquina en un navegador…"), () => { webServePhone = false; webServeOpen = true; });
    commands.register("web.phone", t("capy-web: conectar un teléfono…"), () => { webServePhone = true; webServeOpen = true; });
    commands.register("git.compare", t("Git: comparar ramas o commits"), () => { ensureGitModel(space.id).tab = "compare"; showGit(); });
    commands.register("git.history", t("Git: historial"), () => { ensureGitModel(space.id).tab = "history"; showGit(); });
    commands.register("git.stash", "Git: stash", () => { ensureGitModel(space.id).tab = "stash"; showGit(); });
    commands.register("git.prs", "Git: pull requests", () => { ensureGitModel(space.id).tab = "prs"; showGit(); });
    commands.register("agents.open", t("Agentes: mostrar lista"), () => {
      const showing = navVisible && (ui.nav.sections?.agents?.open ?? true);
      const sections = ui.nav.sections ?? {};
      if (view.compact) return (drawer = "nav");
      saveUi({ ...ui, nav: { ...ui.nav, open: true, sections: { ...sections, agents: { ...sections.agents, open: !showing } } } });
    });
    if (uploadUrl()) {
      commands.register("terminal.attach.files", t("Terminal: adjuntar archivos o imágenes para el agente…"), () => {
        const p = findPanel(tab.tree, tab.focus);
        if (p?.kind === "terminal") requestAttach(p.id);
        else notice = t("Enfoca una terminal para adjuntarle archivos");
      });
    }
    commands.register("terminal.copy", t("Terminal: copiar la selección"), copyTerminalSelection);
    if (!hasFeature("desktopNotifications")) {
      commands.register("notifications.enable", t("Notificaciones: avisarme en este navegador cuando un agente espera"), async () => {
        const result = await enableBrowserNotifications();
        notice = result === "granted" ? t("Notificaciones activadas en este navegador") : result === "unsupported" ? t("Este navegador no permite notificaciones") : t("El navegador no dio permiso para notificaciones");
      });
    }
    commands.register("terminal.attach", t("Terminal: abrir una sesión en curso…"), pickSession);
    commands.register("terminal.closeDetached", t("Terminal: cerrar las sesiones en curso sin panel…"), () => closeDetachedSessions());
    commands.register("agents.handoff", t("Agentes: continuar en otro Space…"), startHandoff);
    commands.register("agents.explain", t("Agentes: explicar el estado del agente"), explainAgentState);
    commands.register("agents.nextWaiting", t("Agentes: ir al siguiente que espera"), () => {
      const waiting = agentEntries.filter((e) => e.state === "waiting");
      if (!waiting.length) return;
      const i = waiting.findIndex((e) => e.panelId === tab.focus);
      selectAgent(waiting[(i + 1) % waiting.length]);
    });
    commands.register("search.open", t("Buscar en el espacio"), () => {
      showLeftView("search");
      setTimeout(() => searchView?.focus(), 0);
    });
    commands.register("skills.open", t("Skills y agentes: mostrar"), showSkills);
    commands.register("note.new", t("Nueva nota"), newNote);
    commands.register("table.resizeColumn", t("Tabla: redimensionar columna"), () => {
      const panel = tableResizePanel(tab.tree, tab.focus);
      if (!panel) return;
      const component = panel.kind === "note" ? editorRefs[panel.id] : viewerRefs[panel.id];
      component?.focusColumnResize?.();
    });
    commands.register("explorer.newFile", t("Explorador: nuevo archivo"), async () => {
      if (!explorerVisible || leftView !== "explorer") showLeftView("explorer");
      await tick();
      explorer?.newFile();
    });
    commands.register("explorer.collapseAll", t("Explorador: colapsar todo"), () => explorer?.collapseAll());
    commands.register("theme.select", t("Tema: elegir tema de color"), pickTheme);
    commands.register("pets.add", t("Mascotas: agregar…"), pickPet);
    commands.register("pets.toggle", t("Mascotas: mostrar u ocultar"), () => setSetting("pets.enabled", !settings["pets.enabled"]));
    commands.register("pets.remove", t("Mascotas: quitar una mascota…"), pickPetToRemove);
    commands.register("pets.removeAll", t("Mascotas: quitar mascotas"), () => (pets.length ? setPets([]) : (notice = t("No hay mascotas"))));
    commands.register("pets.removeBuilds", t("Mascotas: borrar construcciones"), removeBuilds);
    commands.register("pets.removeEverything", t("Mascotas: quitar todas y borrar las construcciones"), removeEverything);
    commands.register("pets.build", t("Mascotas: construir (tiles)"), toggleBuild);
    commands.register("pets.petting", t("Mascotas: acariciar"), togglePetting);
    commands.register("explorer.toggleHidden", t("Explorador: mostrar u ocultar archivos ocultos"), () => setSetting("explorer.showHidden", !settings["explorer.showHidden"]));
    commands.register("font.terminal", t("Fuente: elegir fuente de la terminal"), () => pickFont("terminal.fontFamily", true));
    commands.register("font.editor", t("Fuente: elegir fuente del editor"), () => pickFont("editor.fontFamily", true));
    commands.register("font.ui", t("Fuente: elegir fuente de la interfaz"), () => pickFont("ui.fontFamily", false));
    commands.register("chat.open", t("Agentes: abrir el chat"), () => openChat());
    commands.register("chat.orchestrator", t("Agentes: hablar con el orquestador"), openOrchestratorChat);
    commands.register("activity.open", t("Actividad: ver todo"), openActivity);
    commands.register("board.list", t("Tableros del espacio: mostrar"), showBoards);
    commands.register("space.memory", t("Espacio: abrir su memoria"), () => openMemory());
    commands.register("space.setRoot", t("Espacio: usar la carpeta de la terminal como raíz"), async () => {
      const cwd = await focusedCwd();
      setWs(W.updateSpace(ws, space.id, (s) => ({ ...s, cwd, name: cwd.split("/").filter(Boolean).pop() ?? s.name, explorer: [] })));
    });
    commands.register("config.openFolder", t("Config: mostrar carpeta"), async () => {
      const dir = await invoke("config_dir_path");
      runInTerminal({ kind: "alias", command: `cd ${JSON.stringify(dir)} && ls -la`, name: "config", place: "split", keepOpen: true });
    });
    for (const dir of DIRECTIONS) {
      commands.register(`pane.focus.${dir}`, t("Panel: enfocar {dir}", { dir: t(DIR_LABEL[dir]) }), () => {
        const id = neighbor(tab.tree, tab.focus, dir);
        if (id) setTab((t) => ({ ...t, focus: id, zoom: false }));
        else focusAcross(dir);
      });
      commands.register(`pane.swap.${dir}`, t("Panel: intercambiar {dir}", { dir: t(DIR_LABEL[dir]) }), () => {
        const id = neighbor(tab.tree, tab.focus, dir);
        if (id) setTab((t) => ({ ...t, tree: swap(t.tree, t.focus, id) }));
      });
      commands.register(`pane.resize.${dir}`, t("Panel: agrandar {dir}", { dir: t(DIR_LABEL[dir]) }), () => setTab((t) => ({ ...t, tree: resize(t.tree, t.focus, dir, RESIZE_STEP) })));
    }
    commands.register("pane.newTerminal", t("Panel: nueva terminal"), () => openTerminal(space.cwd));
    commands.register("pane.duplicate", t("Panel: duplicar"), async () => openTerminal(await focusedCwd()));
    commands.register("pane.close", t("Panel: cerrar"), () => closePanel(tab.focus));
    commands.register("pane.move", t("Panel: mover a…"), () => {
      const corner = layouts[tab.pinned ? "side" : "main"]?.panelCorner(tab.focus);
      if (corner) moveMenu = { panelId: tab.focus, at: { right: window.innerWidth - corner.right + 8, top: corner.top + 32 } };
    });
    commands.register("pane.zoom", t("Panel: zoom"), () => {
      // The compact view already shows one panel; the zoom is shared with the other clients (D45).
      if (!view.compact) setTab((t) => ({ ...t, zoom: !t.zoom }));
    });
    const zoomFocused = (steps) => { const p = findPanel(tab.tree, tab.focus); if (p && ["terminal", "editor", "note", "markdown", "browser", "question", "board", "chat", "activity", "memory", "skills", "boards"].includes(p.kind)) zoomPanel(p, steps); };
    commands.register("pane.textZoomIn", t("Panel: agrandar texto (Ctrl+rueda)"), () => zoomFocused(1));
    commands.register("pane.textZoomOut", t("Panel: achicar texto (Ctrl+rueda)"), () => zoomFocused(-1));
    commands.register("pane.textZoomReset", t("Panel: texto al 100%"), () => zoomFocused(0));
    commands.register("pane.resizeMode", t("Panel: modo resize"), () => (resizeMode = true));
    commands.register("pane.resizeMode.exit", t("Panel: salir del modo resize"), () => (resizeMode = false));
    commands.register("tab.new", t("Pestaña: nueva"), () => setWs(W.addTab(ws, W.newTab(space.cwd))));
    commands.register("tab.close", t("Pestaña: cerrar"), () => closeTab(mainTab.id));
    commands.register("tab.reopen", t("Pestaña: reabrir cerrada"), () => setWs(W.reopenTab(ws)));
    commands.register("tab.rename", t("Pestaña: renombrar"), () => requestAnimationFrame(() => tabBar?.startRename(mainTab.id)));
    commands.register("tab.mruNext", t("Pestaña: siguiente reciente"), () => { mruCycling = true; setWs(W.cycleMru(ws, 1)); });
    commands.register("tab.mruPrevious", t("Pestaña: anterior reciente"), () => { mruCycling = true; setWs(W.cycleMru(ws, -1)); });
    for (let n = 1; n <= 9; n++) commands.register(`tab.goto.${n}`, t("Pestaña: ir a {n}", { n }), () => setWs(W.gotoTab(ws, n)));
    commands.register("space.new", t("Espacio: nuevo desde carpeta…"), createSpace);
    commands.register("space.connectSsh", t("Espacio: conectar por SSH…"), () => (sshConnectOpen = true));
    commands.register("ssh.reconnect", t("SSH: reconectar espacio actual"), async () => {
      if (!space?.host) return (notice = t("El espacio actual es local"));
      sshStatuses = { ...sshStatuses, [space.host]: "reconnecting" };
      try {
        const { host } = space;
        const res = await invoke("ssh_reconnect", { host });
        if (res?.home) remoteHomes[host] = res.home;
        sshStatuses = { ...sshStatuses, [space.host]: "connected" };
        notice = t("Reconectado a {host}", { host: space.host });
      } catch (e) {
        sshStatuses = { ...sshStatuses, [space.host]: "error" };
        notice = String(e);
      }
    });
    commands.register("ssh.disconnect", t("SSH: desconectar host actual"), () => {
      if (!space?.host) return (notice = t("El espacio actual es local"));
      invoke("ssh_disconnect", { host: space.host });
      sshStatuses = { ...sshStatuses, [space.host]: "error" };
      notice = t("Desconectado de {host}", { host: space.host });
    });
    commands.register("space.changeFolder", t("Espacio: cambiar carpeta…"), () => changeSpaceFolder(space.id));
    commands.register("space.close", t("Espacio: cerrar"), () => closeSpace(space.id));
    commands.register("space.icon", t("Espacio: elegir ícono…"), () => pickSpaceIcon(space.id));
    commands.register("space.previous", t("Espacio: anterior"), () => setWs(W.cycleSpace(ws, -1)));
    commands.register("space.next", t("Espacio: siguiente"), () => setWs(W.cycleSpace(ws, 1)));
    commands.register("terminal.togglePassthrough", t("Terminal: passthrough de teclas"), () => (passthrough = !passthrough));
    commands.register("terminal.clearRecovery", t("Terminal: limpiar historial guardado"), async () => {
      try {
        const count = await invoke("term_clear_recovery", { host: space?.host ?? null });
        notice = count
          ? tn(count, "Se limpió 1 archivo de historial guardado", "Se limpiaron {n} archivos de historial guardado")
          : t("No había historial guardado para limpiar");
      } catch (e) {
        notice = String(e);
      }
    });
  }

  function keyContext() {
    const terminalFocus = document.activeElement?.hasAttribute("data-terminal-input") ?? false;
    return { terminalFocus, passthrough, resizeMode };
  }

  function onKeyDown(e) {
    if (e.isComposing || confirmDialog || moves.length) return;
    const command = keymap.resolve(chordFromEvent(e), keyContext());
    if (palette && !command?.startsWith("palette.")) return;
    if (command && commands.run(command)) {
      releaseKeyboard();
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (resizeMode) {
      e.preventDefault();
      e.stopPropagation();
    }
  }

  function onKeyUp(e) {
    if (e.key !== "Control" || !mruCycling) return;
    mruCycling = false;
    setWs(W.selectTab(ws, tab.id));
  }

  async function loadAliases() {
    try {
      const text = await invoke("config_read", { name: "aliases" });
      aliases = text ? parseAliases(JSON.parse(text)) : [];
    } catch (e) {
      notice = t("aliases.json inválido: {error}", { error: e });
    }
  }

  async function loadKeys() {
    try {
      const text = await invoke("config_read", { name: "keys" });
      const next = new Keymap(undefined, text ? parseKeysJson(JSON.parse(text)) : [], reservedChords());
      const conflicts = next.conflicts();
      keymap = next;
      notice = conflicts.length ? t("keys.json: conflicto en {keys}", { keys: conflicts.map((c) => c.key).join(", ") }) : "";
    } catch (e) {
      notice = t("keys.json inválido, se mantienen los atajos anteriores: {error}", { error: e });
    }
  }

  /** Name of one panel: what its tab would show with it focused. */
  const panelLabel = (p) => labelFor({ tree: p, title: null, focus: p.id });

  function labelFor(tb) {
    const focused = findPanel(tb.tree, tb.focus);
    if (tb.title) {
      const dirty = (focused?.kind === "editor" || focused?.kind === "note") && dirtyPanels[focused.id];
      return dirty ? `${tb.title} ●` : tb.title;
    }
    if (focused?.kind === "editor" || focused?.kind === "note") return `${nameOf(focused)}${dirtyPanels[focused.id] ? " ●" : ""}`;
    if (focused && VIEWER_KINDS.includes(focused.kind)) return tabName(focused.state.path);
    if (focused?.kind === "browser") return panelTitle(focused.state);
    if (focused?.kind === "settings") return t("Ajustes");
    if (focused?.kind === "question") return focused.state.question;
    if (focused?.kind === "board") return focused.state.title;
    if (focused?.kind === "chat") return t("Chat de agentes");
    if (focused?.kind === "activity") return t("Actividad");
    if (focused?.kind === "memory") return t("Memoria");
    if (focused?.kind === "skills") return t("Skills y agentes");
    if (focused?.kind === "boards") return t("Tableros");
    if (focused?.kind === "diff") {
      const s = focused.state;
      const tag = s.prNumber != null ? `PR #${s.prNumber}` : s.baseRef && s.headRef ? compareLabel(s.baseRef, s.headRef, s.threeDot ?? true) : s.short || "diff";
      return s.multi ? tag : `${fileName(s.path)} (${tag})`;
    }
    const title = focused && titles[focused.id];
    // Shells set "user@host:path"; the prefix is the same on every tab and hides the useful part.
    if (title) return title.replace(/^[^@\s]+@[^:\s]+:\s*/, "") || title;
    const cwd = focused?.state.cwd ?? "";
    return cwd.split("/").filter(Boolean).pop() ?? "~";
  }

  const openPaths = $derived(
    ws && space
      ? [...new Set(space.tabs.flatMap((t) => panels(t.tree)).filter((p) => isFileKind(p.kind)).map((p) => p.state.path).filter(Boolean))].sort().join("\n")
      : "",
  );
  $effect(() => {
    invoke("file_watch", { paths: [...(openPaths ? openPaths.split("\n") : []), ...new Set([...(eventsSignals ? eventsSignals.split("\n") : []), ...(chatSignal && !space?.host ? [chatSignal] : []), ...(notices.signal && !space?.host ? [notices.signal] : [])])], host: space?.host ?? null });
    // The bell is always of this machine.
    if (space?.host && notices.signal) invoke("file_watch", { paths: [notices.signal], host: null });
  });

  const chatSignal = $derived(chat?.signal ?? null);
  // The watcher is of the machine of the Space, so in a remote one the chat is asked now and then.
  $effect(() => {
    if (!space?.host || !space.tabs.some((tb) => panels(tb.tree).some((p) => p.kind === "chat"))) return;
    const timer = setInterval(loadChat, 5000);
    return () => clearInterval(timer);
  });
  const eventsSpaceKey = $derived(space ? `${space.id}\0${space.host ?? ""}` : null);
  $effect(() => {
    if (eventsSpaceKey) untrack(() => { spaceHistory.load(); loadChat(); loadNotices(); });
  });

  const spaceGitKey = $derived(space ? `${space.id}\0${space.cwd}\0${space.host ?? ""}` : null);
  $effect(() => {
    if (!spaceGitKey) return;
    gitSeq++;
    gitStatuses = [];
    gitFolders = [];
    refreshGit(0);
  });

  $effect(() => {
    if (!tab) return;
    getCurrentWindow().setTitle(`${labelFor(tab)} — capy`).catch(() => {});
  });

  onMount(async () => {
    onConnectionBack(saveWaiting);
    onConnection((state) => (connection = state));
    let told = null;
    onNotLinked((why) => {
      if (why) notice = told = t("Este navegador no quedó vinculado: {why}", { why });
      else if (notice === told) notice = "";
    });
    registerCommands();
    const [info, saved, bench, savedPalette] = await Promise.all([
      invoke("app_info"),
      invoke("state_load", { name: "workspace" }),
      benchConfig(),
      invoke("state_load", { name: "palette" }),
    ]);
    try {
      const parsed = savedPalette ? JSON.parse(savedPalette) : {};
      paletteState = { commandMru: Array.isArray(parsed.commandMru) ? parsed.commandMru : [], recentRuns: Array.isArray(parsed.recentRuns) ? parsed.recentRuns : [] };
    } catch {
      // A corrupt palette history only loses recency ordering.
    }
    home = info.home ?? "/";
    testingBuild = info.is_release === false;
    // A client with no workspace of its own (the first browser on this machine) starts from the
    // Spaces the machine keeps rather than a new "main" the other clients would then import.
    const adopted = saved ? null : adoptedWorkspace(await invoke("space_state_list", { host: null }).catch(() => []), home);
    let initial = saved ? W.deserialize(saved, home) : (adopted?.ws ?? W.emptyWorkspace(home));
    for (let i = 1; i < (bench.terminals ?? 1); i++) {
      initial = W.splitFocused(initial, W.terminalPanel(home), i % 2 ? "row" : "column");
    }
    if (hasFeature("webPanels")) await invoke("browser_hide_all").catch(() => {});
    setWs(initial);
    try {
      const parsed = JSON.parse((await invoke("state_load", { name: "space-sync" }).catch(() => null)) ?? "{}");
      if (parsed?.synced && typeof parsed.synced === "object") spaceSync = parsed.synced;
      if (parsed?.pendingDeletes && typeof parsed.pendingDeletes === "object") pendingDeletes = parsed.pendingDeletes;
    } catch {
      // Without the last agreed copies the first sync merges with no base: nothing is lost.
    }
    for (const { stored } of adopted?.found ?? []) setSynced(stored.id, stored);
    queueSpaceSync(() => syncHost(null));
    if (hasFeature("notes")) invoke("note_gc", { live: initial.spaces.flatMap((s) => s.tabs.flatMap((t) => panels(t.tree))).filter((p) => p.kind === "note").map((p) => p.id) }).catch(() => {});
    const savedUi = await invoke("state_load", { name: "ui" }).catch(() => null);
    try {
      if (savedUi) {
        const saved = JSON.parse(savedUi);
        ui = { ...ui, ...saved, nav: { ...ui.nav, ...saved.nav }, mode: saved.mode === "editor" ? "editor" : "normal" };
        if (ui.left.view === "agents") ui.left = { ...ui.left, view: "explorer" };
      }
    } catch {
      // Panel sizes are cosmetic; a corrupt file just resets them.
    }
    loadIcons().then(() => (iconsReady = true));
    await Promise.all([loadKeys(), loadAliases(), loadSettings()]);
    loadPlugins({ disabled: settings["plugins.disabled"], onError: (text) => (notice = text) }).then((loaded) => {
      loadedPlugins = loaded;
      petKinds = pluginPets(loaded, (text) => (notice = text));
      tilesets = pluginTilesets(loaded, (text) => (notice = text));
      pluginBuilt = pluginStructures(loaded, (text) => (notice = text));
    });
    invoke("state_load", { name: "pets-world" }).then((text) => { if (text) worldBase = parseWorld(text); }).catch(() => {});
    invoke("state_load", { name: "pets-structures" }).then((text) => { if (text) userStructures = parseStructures(text); }).catch(() => {});
    invoke("state_load", { name: "pets" }).then((text) => (pets = parsePets(text))).catch(() => {});
    setTimeout(() => checkUpdates(), UPDATE_FIRST_CHECK_MS);
    setInterval(() => checkUpdates(), UPDATE_EVERY_MS);
    if (hasFeature("desktopApps")) invoke("web_serve_status").then((r) => (webServing = !!r)).catch(() => {});
    const agentEvents = new Channel();
    agentEvents.onmessage = onAgentEvent;
    invoke("agents_listen", { events: agentEvents });
    loadAgents();
    invoke("term_list").then((sessions) => {
      const states = {};
      for (const s of sessions) if (s.agent) states[sessionKey(null, s.id)] = { agent: s.agent, state: normalizeState(s.agent_state) };
      agentStates = { ...states, ...agentStates };
    }).catch(() => {});
    invoke("state_load", { name: "remotes" }).then((text) => {
      if (text) {
        const parsed = JSON.parse(text);
        if (Array.isArray(parsed)) recentRemotes = parsed;
      }
    }).catch(() => {});
    const stopAskpass = await listen("ssh-askpass", (ev) => {
      askpassRequest = ev.payload;
    });
    const stopSshStatus = onSshStatus((host, status) => {
      sshStatuses = { ...sshStatuses, [host]: status };
      if (status === "connected" && latestWs && W.activeSpace(latestWs)?.host === host) refreshGit(0);
      if (status === "connected") queueSpaceSync(() => syncHost(host));
    });
    stopSshEvents = () => { stopAskpass(); stopSshStatus(); };
    // Auto-connect any saved SSH spaces in the background so their terminals and explorers attach.
    const savedHosts = hasFeature("ssh") ? [...new Set(initial.spaces.map((s) => s.host).filter(Boolean))] : [];
    for (const h of savedHosts) {
      sshStatuses = { ...sshStatuses, [h]: "connecting" };
      invoke("ssh_connect", { host: h, forceRestartDaemon: false })
        .then((res) => {
          if (res.home) remoteHomes[h] = res.home;
          sshStatuses = { ...sshStatuses, [h]: res.protocol_mismatch != null ? "error" : "connected" };
        })
        .catch(() => {
          sshStatuses = { ...sshStatuses, [h]: "error" };
        });
    }
    const stopGit = await listen("git-changed", () => refreshGit());
    const stopSpaceEvents = await listen("file-changed", (ev) => {
      if (ev.payload === chatSignal) {
        clearTimeout(chatTimer);
        chatTimer = setTimeout(loadChat, 100);
      }
      if (ev.payload === notices.signal) {
        clearTimeout(noticesTimer);
        noticesTimer = setTimeout(loadNotices, 100);
      }
      if (eventsSignals.split("\n").includes(ev.payload)) spaceHistory.loadSoon();
    });
    const noticeFromUrl = takeNoticeFromUrl();
    if (noticeFromUrl) openNoticeById(noticeFromUrl);
    const stopNotices = onNoticePressed(openNoticeById);
    const stopPetControl = await listen("pet-control", (ev) => onPetControl(ev.payload));
    const stopBoards = await hearBoards({ onFocus: focusBoard, onOpen: openFromBoard, onZoom: zoomBoard });
    const stopUiControl = await listen("ui-control", (ev) => onUiControl(ev.payload));
    const onWindowFocus = () => {
      refreshGit(0);
      if (hasFeature("desktopApps")) invoke("web_serve_status").then((r) => (webServing = !!r)).catch(() => {});
      pullHostedSpaces();
      countDetached();
    };
    window.addEventListener("focus", onWindowFocus);
    stopGitWatch = () => { stopGit(); stopSpaceEvents(); stopPetControl(); stopUiControl(); stopBoards(); stopNotices(); window.removeEventListener("focus", onWindowFocus); };
    stopConfigWatch = await listen("config-changed", (event) => {
      if (event.payload === "keys") loadKeys();
      if (event.payload === "aliases") loadAliases();
      if (event.payload === "settings") loadSettings();
      if (event.payload === "agents") loadAgents();
    });
    const live = new Set(allPanels().map(({ panel: p }) => p.id));
    for (const key of await invoke("backup_keys").catch(() => [])) if (!live.has(key)) invoke("backup_delete", { key });
    if (bench.open) openFile(bench.open);
    mark("ready");
  });

  onDestroy(() => { stopConfigWatch?.(); stopGitWatch?.(); stopSshEvents?.(); clearTimeout(gitTimer); spaceHistory.stop(); clearTimeout(noticesTimer); });
</script>

<svelte:window onkeydowncapture={(e) => { newTab.record(e); onKeyDown(e); }} onkeyup={onKeyUp} onmousedowncapture={(e) => { releaseKeyboard(); newTab.record(e); }} onclickcapture={newTab.record} />

{#snippet panelSwitcher(tb)}
  {#if view.compact && panels(tb.tree).length > 1}
    <PanelSwitcher panels={panels(tb.tree)} focus={tb.focus} labelOf={panelLabel} onSelect={(id) => takeKeyboard({ id }, tb)} />
  {/if}
{/snippet}

{#snippet tabLayout(tb, place)}
  {#key tb.id}
    <LayoutView
      bind:this={layouts[place]}
      tree={tb.tree}
      focus={tb.focus}
      hasKeyboard={tb.id === tab.id}
      zoom={tb.zoom || view.compact}
      floats={tb.floats ?? {}}
      onRatio={(tree) => setTab((x) => ({ ...x, tree }), tb.id)}
      onFloatBox={(id, box) => setTab((x) => ({ ...x, floats: { ...(x.floats ?? {}), [id]: box } }), tb.id)}
      onMovePanel={(id, target) => setWs(W.movePanel(latestWs, id, target.kind === "newTab" && !target.spaceId ? { ...target, spaceId: space.id } : target))}
    >
      {#snippet panel(p)}{@render panelBody(p, tb)}{/snippet}
    </LayoutView>
  {/key}
{/snippet}

{#snippet panelBody(p, tb)}
  {#if p.kind === "terminal"}
    {@const a = agentOfPanel(p)}
    <PanelFrame
      title={a ? a.agent : (titles[p.id] ?? "").replace(/^[^@\s]+@[^:\s]+:\s*/, "") || "terminal"}
      subtitle={homeShort(p.state.cwd ?? space.cwd)}
      icon={panelIcon(p, { agent: agentView(a), iconsReady: areFileIconsReady() })}
      focused={hasKeyboard(p, tb)}
      zoom={p.state.zoom ?? 1}
      onZoom={(steps) => zoomPanel(p, steps)}
      onFocusRequest={() => takeKeyboard(p, tb)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    <TerminalPanel
      sessionId={p.state.sessionId ?? null}
      remoteHost={space.host ?? null}
      cwd={p.state.cwd ?? space.cwd}
      run={p.state.run ?? null}
      keepOpen={p.state.keepOpen ?? true}
      attach={attachRequest.panelId === p.id ? attachRequest.n : 0}
      draft={p.state.draft ?? null}
      closeOnExit={!p.state.run && !p.state.ran}
      focused={hasKeyboard(p, tb)}
      {focusTick}
      {themeTick}
      restoreScrollback={settings["terminal.restoreScrollback"]}
      zoom={p.state.zoom ?? 1}
      passthrough={passthrough}
      touch={view.touch}
      keyboardOpen={view.keyboard}
      onExitPassthrough={() => (passthrough = false)}
      agent={agentOfPanel(p)}
      onFocusRequest={() => takeKeyboard(p, tb)}
      onSession={(info) => patchPanelState(p.id, { sessionId: info.id, cwd: info.cwd ?? p.state.cwd, run: null, draft: undefined, ran: p.state.ran || !!p.state.run })}
      onTitle={(title) => (titles = { ...titles, [p.id]: title })}
      onClosed={() => closePanel(p.id, true)}
      onOpenFile={(path) => openFile(path)}
      onNotice={(text) => (notice = text)}
    />
    </PanelFrame>
  {:else if p.kind === "editor"}
    <PanelFrame
      title="{fileName(p.state.path)}{dirtyPanels[p.id] ? ' ●' : ''}"
      subtitle={dirOf(p.state.path)}
      icon={panelIcon(p, { agent: null, iconsReady: areFileIconsReady() })}
      focused={hasKeyboard(p, tb)}
      zoom={p.state.zoom ?? 1}
      onZoom={(steps) => zoomPanel(p, steps)}
      onFocusRequest={() => takeKeyboard(p, tb)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    {#await loadEditor() then { default: EditorPanel }}
    <EditorPanel
      bind:this={editorRefs[p.id]}
      panelId={p.id}
      onNotice={(text) => (notice = text)}
      path={p.state.path}
      remoteHost={space.host ?? null}
      relativePath={relativeTo(space.cwd, p.state.path)}
      viewState={p.state.view ?? null}
      goto={p.state.goto ?? null}
      focused={hasKeyboard(p, tb)}
      {focusTick}
      {themeTick}
      {tokenColors}
      {settings}
      gitStatus={statusForFile(gitStatuses, p.state.path)}
      onDirty={(d) => (dirtyPanels = { ...dirtyPanels, [p.id]: d })}
      onViewState={(v) => patchPanelState(p.id, { view: v, goto: null })}
      onFocusRequest={() => takeKeyboard(p, tb)}
      onOpenInTerminal={(command) => runInTerminal({ kind: "alias", command, name: "less", place: "split", keepOpen: false })}
      onCompare={compareEditor}
      onPreview={previewFor(p.state.path) ? () => openFile(p.state.path, null, { split: true, as: previewFor(p.state.path) }) : null}
      onPreferViewer={previewFor(p.state.path) === "json" && !p.state.asText ? () => reopenAs(p.id, "json") : null}
      wrap={p.state.wrap ?? null}
      zoom={p.state.zoom ?? 1}
      onOpenViewer={binaryViewer(p.state.path) ? () => reopenAs(p.id, binaryViewer(p.state.path)) : null}
      onOpenExternal={(path) => invoke("open_path", { path }).catch((e) => (notice = String(e)))}
    />
    {/await}
    </PanelFrame>
  {:else if VIEWER_KINDS.includes(p.kind)}
    {#await loadViewer(p.kind) then { default: Viewer }}
    <Viewer
      bind:this={viewerRefs[p.id]}
      path={p.state.path}
      remoteHost={space.host ?? null}
      relativePath={relativeTo(space.cwd, p.state.path)}
      focused={hasKeyboard(p, tb)}
      zoom={p.kind === "markdown" ? (p.state.zoom ?? 1) : null}
      onZoom={(steps) => zoomPanel(p, steps)}
      {themeTick}
      {tokenColors}
      onFocusRequest={() => takeKeyboard(p, tb)}
      viewState={p.state.view ?? null}
      onViewState={(view) => patchPanelState(p.id, { view: view ?? undefined })}
      tableCells={settings["markdown.tableCells"]}
      tableState={p.state.tables ?? null}
      onTableState={(tables) => patchPanelState(p.id, { tables: tables && Object.keys(tables).length ? tables : undefined })}
      onOpenText={() => reopenAs(p.id, "editor")}
      onOpenPath={(path) => openFile(path)}
      onOpenExternal={(path) => invoke("open_path", { path }).catch((e) => (notice = String(e)))}
      onNotice={(text) => (notice = text)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    </Viewer>
    {/await}
  {:else if p.kind === "diff" && p.state.multi}
    {#await loadMultiDiff() then { default: MultiDiffPanel }}
    <MultiDiffPanel
      root={p.state.root ?? ""}
      remoteHost={space.host ?? null}
      baseRef={p.state.baseRef ?? null}
      headRef={p.state.headRef ?? null}
      threeDot={p.state.threeDot ?? true}
      prNumber={p.state.prNumber ?? null}
      prTitle={p.state.prTitle ?? ""}
      prUrl={p.state.prUrl ?? ""}
      inline={p.state.inline ?? false}
      {themeTick}
      {tokenColors}
      onFocusRequest={() => takeKeyboard(p, tb)}
      onOpenFile={(path) => openFile(path)}
      onOpenFileDiff={(file) => openDiffInNewTab(fileDiffState(p.state, file))}
      onInline={(inline) => patchPanelState(p.id, { inline })}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    </MultiDiffPanel>
    {/await}
  {:else if p.kind === "diff"}
    {#await loadDiff() then { default: DiffPanel }}
    {#key p.state.inline ?? false}
    <DiffPanel
      panelId={p.id}
      root={p.state.root ?? ""}
      remoteHost={space.host ?? null}
      path={p.state.path}
      orig={p.state.orig ?? null}
      staged={p.state.staged ?? false}
      compare={p.state.compare ?? false}
      commit={p.state.commit ?? null}
      short={p.state.short ?? ""}
      baseRef={p.state.baseRef ?? null}
      headRef={p.state.headRef ?? null}
      threeDot={p.state.threeDot ?? true}
      prNumber={p.state.prNumber ?? null}
      prUrl={p.state.prUrl ?? ""}
      inline={p.state.inline ?? false}
      {gitTick}
      {themeTick}
      {tokenColors}
      onFocusRequest={() => takeKeyboard(p, tb)}
      onOpenFile={(path) => openFile(path)}
      onConfirm={askConfirm}
      onNotice={(text) => (notice = text)}
      onInline={(inline) => patchPanelState(p.id, { inline })}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    </DiffPanel>
    {/key}
    {/await}
  {:else if p.kind === "note"}
    {#await loadNote() then { default: CapyNotePanel }}
    <CapyNotePanel
      bind:this={editorRefs[p.id]}
      panelId={p.id}
      path={p.state.path}
      remoteHost={space.host ?? null}
      relativePath={p.state.path ? relativeTo(space.cwd, p.state.path) : ""}
      zoom={p.state.zoom ?? 1}
      onFocusRequest={() => takeKeyboard(p, tb)}
      onDirty={(d) => (dirtyPanels = { ...dirtyPanels, [p.id]: d })}
      onNotice={(text) => (notice = text)}
      onConfirm={askConfirm}
      onPath={(path) => patchPanelState(p.id, { path })}
      onSendToAgent={(markdown) => sendToAgent(markdown)}
      defaultDir={space.cwd}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    </CapyNotePanel>
    {/await}
  {:else if p.kind === "question"}
    <PanelFrame
      title={t("Pregunta de {agent}", { agent: p.state.agent })}
      icon={panelIcon(p, { agent: null, iconsReady: areFileIconsReady() })}
      secondaryIcon={configuredAgentIcon(p.state.agent)}
      focused={hasKeyboard(p, tb)}
      zoom={p.state.zoom ?? 1}
      onZoom={(steps) => zoomPanel(p, steps)}
      onFocusRequest={() => takeKeyboard(p, tb)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    {#await loadQuestion() then { default: QuestionPanel }}
    {#key p.state.id}
    <QuestionPanel
      state={p.state}
      isLocal={!space.host}
      isLast={questionOf(ws, p.state.terminal)?.panel.id === p.id}
      agent={agentStates[sessionKey(null, p.state.terminal)]?.agent ? agentStates[sessionKey(null, p.state.terminal)] : null}
      isKnown={controlAsked[p.state.terminal] === p.state.id}
      focused={hasKeyboard(p, tb)}
      {themeTick}
      {tokenColors}
      zoom={p.state.zoom ?? 1}
      onState={(patch, id) => patchQuestion(p.id, id, patch)}
      onNotice={(text) => (notice = text)}
      onFocusRequest={() => takeKeyboard(p, tb)}
      onOpenPath={(path) => openFile(path)}
    />
    {/key}
    {/await}
    </PanelFrame>
  {:else if p.kind === "chat"}
    <PanelFrame
      title={t("Chat de agentes")}
      icon={panelIcon(p, { agent: null, iconsReady: areFileIconsReady() })}
      focused={hasKeyboard(p, tb)}
      zoom={p.state.zoom ?? 1}
      onZoom={(steps) => zoomPanel(p, steps)}
      onFocusRequest={() => takeKeyboard(p, tb)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    {#await loadChatPanel() then { default: ChatPanel }}
    <ChatPanel
      {rooms}
      agents={localAgents}
      selected={p.state.conversation ?? null}
      currentSpace={space?.host ? null : space?.id}
      spaces={ws?.spaces.filter((s) => !s.host) ?? []}
      target={chatTarget?.panelId === p.id ? chatTarget : null}
      focused={hasKeyboard(p, tb)}
      {focusTick}
      zoom={p.state.zoom ?? 1}
      {themeTick}
      {tokenColors}
      {agentIcon}
      onTarget={() => (chatTarget = null)}
      onSelect={(conversation) => patchPanelState(p.id, { conversation })}
      onMessage={(number) => {
        patchPanelState(p.id, { conversation: conversationOf(rooms, number) });
        chatTarget = { panelId: p.id, number, tick: ++chatTargetTick };
      }}
      onChanged={loadChat}
      onNotice={(text) => (notice = text)}
      view={p.state.view ?? null}
      onView={(view, isKept) => patchPanelState(p.id, { view, ...(isKept ? {} : { conversation: null }) })}
      onLead={leadOrchestrator}
      onPickLead={pickOrchestrator}
      onClear={clearChat}
      onTerminal={goToAgentTerminal}
      onFocusRequest={() => takeKeyboard(p, tb)}
      onOpenPath={openFromChat}
    />
    {/await}
    </PanelFrame>
  {:else if p.kind === "memory"}
    <PanelFrame
      title={t("Memoria")}
      icon={panelIcon(p, { agent: null, iconsReady: areFileIconsReady() })}
      focused={hasKeyboard(p, tb)}
      zoom={p.state.zoom ?? 1}
      onZoom={(steps) => zoomPanel(p, steps)}
      onFocusRequest={() => takeKeyboard(p, tb)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    {#await loadMemoryPanel() then { default: MemoryPanel }}
    <MemoryPanel
      space={memorySpace}
      news={spaceEvents}
      selected={p.state.selected ?? null}
      canEdit={hasFeature("notes")}
      onWatch={spaceHistory.watch}
      focused={hasKeyboard(p, tb)}
      {focusTick}
      zoom={p.state.zoom ?? 1}
      {themeTick}
      onSelect={(selected) => patchPanelState(p.id, { selected })}
      onOpen={(path) => openFile(path)}
      onInstructions={openInstructions}
      onOpenPath={openFromChat}
      onNotice={(text) => (notice = text)}
      onFocusRequest={() => takeKeyboard(p, tb)}
    />
    {/await}
    </PanelFrame>
  {:else if p.kind === "skills" || p.kind === "boards"}
    {@const title = p.kind === "skills" ? t("Skills y agentes") : t("Tableros del espacio")}
    <PanelFrame
      {title}
      subtitle={p.kind === "skills" ? placeOfFolder(skillsFolder).hint : ""}
      subtitleIsPath={false}
      icon={panelIcon(p, { agent: null, iconsReady: areFileIconsReady() })}
      focused={hasKeyboard(p, tb)}
      zoom={p.state.zoom ?? 1}
      onZoom={(steps) => zoomPanel(p, steps)}
      onFocusRequest={() => takeKeyboard(p, tb)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
      <ListPanel label={title} focused={hasKeyboard(p, tb)} {focusTick} zoom={p.state.zoom ?? 1} touch={view.touch} onFocusRequest={() => takeKeyboard(p, tb)}>
        {#if p.kind === "skills"}
          <SkillsView root={skillsFolder} remoteHost={space.host ?? null} onOpen={(path) => openFile(path)} />
        {:else}
          <BoardsView boards={space.host ? null : boardsOf(space)} shown={shownBoards} onOpen={(board) => openBoard(board)} onDelete={deleteBoard} />
        {/if}
      </ListPanel>
    </PanelFrame>
  {:else if p.kind === "activity"}
    <PanelFrame
      title={t("Actividad")}
      icon={panelIcon(p, { agent: null, iconsReady: areFileIconsReady() })}
      focused={hasKeyboard(p, tb)}
      zoom={p.state.zoom ?? 1}
      onZoom={(steps) => zoomPanel(p, steps)}
      onFocusRequest={() => takeKeyboard(p, tb)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    {#await loadActivityPanel() then { default: ActivityPanel }}
    <ActivityPanel
      events={spaceEvents.id === space.id ? spaceEvents.events : []}
      unseen={unseenEvents}
      filter={spUi.activityFilter}
      isLocal={!space.host}
      onWatch={spaceHistory.watch}
      focused={hasKeyboard(p, tb)}
      {focusTick}
      zoom={p.state.zoom ?? 1}
      onFilter={(activityFilter) => setSpaceUi({ activityFilter })}
      onSeen={markEventsSeen}
      onOpen={openActivityEvent}
      onFocusRequest={() => takeKeyboard(p, tb)}
    />
    {/await}
    </PanelFrame>
  {:else if p.kind === "board"}
    <PanelFrame
      title={p.state.title}
      icon={panelIcon(p, { agent: null, iconsReady: areFileIconsReady() })}
      focused={hasKeyboard(p, tb)}
      zoom={p.state.zoom ?? 1}
      onZoom={(steps) => zoomPanel(p, steps)}
      onFocusRequest={() => takeKeyboard(p, tb)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    {#await loadBoard() then { default: BoardPanel }}
    {#key boardKey(p.state)}
    <BoardPanel
      bind:this={boardRefs[p.id]}
      panelId={p.id}
      state={p.state}
      isLocal={!space.host}
      focused={hasKeyboard(p, tb)}
      {focusTick}
      {themeTick}
      {tokenColors}
      zoom={p.state.zoom ?? 1}
      onNotice={(text) => (notice = text)}
      onFocusRequest={() => takeKeyboard(p, tb)}
      onOpenPath={(path) => openFile(path)}
      onOpenFile={(file) => openFromBoard(p.id, file)}
      onTitles={(titles) => (boardTitles = { ...boardTitles, [p.id]: { id: p.state.id, titles } })}
    />
    {/key}
    {/await}
    </PanelFrame>
  {:else if p.kind === "browser"}
    {#await loadBrowser() then { default: BrowserPanel }}
    <BrowserPanel
      panelId={p.id}
      state={p.state}
      focused={hasKeyboard(p, tb)}
      {focusTick}
      zoom={p.state.zoom ?? 1}
      onZoom={(steps) => zoomPanel(p, steps)}
      onFocusRequest={() => takeKeyboard(p, tb)}
      onState={(patch) => patchPanelState(p.id, patch)}
      onPopup={(url) => { newTab.drop(); openBrowserPanel({ url, browser: p.state.browser, profile: p.state.profile }); }}
      onChangeBrowser={() => (browserDialog = { url: p.state.url, panel: p })}
      onOpenWindow={(url, choice) => launchPage(choice ? { url, ...choice, remember: true } : { url, app: true })}
      onNotice={(text) => (notice = text)}
    >
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    </BrowserPanel>
    {/await}
  {:else if p.kind === "settings"}
    <PanelFrame title={t("Ajustes")} icon={panelIcon(p, { agent: null, iconsReady: areFileIconsReady() })} focused={hasKeyboard(p, tb)} onFocusRequest={() => takeKeyboard(p, tb)}>
      {#snippet controls()}{@render paneControls(p, tb)}{/snippet}
    {#await loadSettingsPanel() then { default: SettingsPanel }}
    <SettingsPanel
      {settings}
      onSet={setSetting}
      onOpenJson={(name) => openConfigJson(name, p.id)}
      onConfirm={askConfirm}
      onFocusRequest={() => takeKeyboard(p, tb)}
    />
    {/await}
    </PanelFrame>
  {/if}
{/snippet}

{#snippet paneControls(p, tb)}
  <PanelControls
    compact={view.compact}
    before={p.kind === "board" ? boardControls(p) : []}
    preview={p.kind === "editor" && previewFor(p.state.path) ? () => previewInPlace(p) : null}
    raw={hasRaw(p) ? () => reopenAs(p.id, "editor") : null}
    wrap={p.kind === "editor" ? { on: p.state.wrap ?? settings["editor.wordWrap"], toggle: () => patchPanelState(p.id, { wrap: !(p.state.wrap ?? settings["editor.wordWrap"]) }) } : null}
    attach={p.kind === "terminal" && uploadUrl() ? () => requestAttach(p.id) : null}
    zoomed={tb.zoom && tb.focus === p.id}
    floating={!!tb.floats?.[p.id]}
    onFloat={() => toggleFloat(p)}
    onMove={(at) => (moveMenu = { panelId: p.id, at })}
    onZoom={() => { takeKeyboard(p, tb); setTab((x) => ({ ...x, zoom: !(tb.zoom && tb.focus === p.id) }), tb.id); }}
    onSplitRight={() => splitBeside(p, "row")}
    onSplitDown={() => splitBeside(p, "column")}
    onClose={() => closePanel(p.id)}
  />
{/snippet}

<ResizeEdges />
<div class="window" class:compact={view.compact} bind:this={windowEl} bind:clientWidth={windowW} bind:clientHeight={windowH}>
  {#if ws}
    {#if view.compact && drawer}<button class="scrim" aria-label={t("Cerrar")} onclick={() => (drawer = null)}></button>{/if}
    {#if navVisible}
      <NavSidebar
        width={ui.nav.width}
        rail={!view.compact && !!ui.nav.rail}
        testing={testingBuild}
        compact={view.compact}
        onRail={(rail) => (view.compact ? (drawer = null) : saveUi({ ...ui, nav: { ...ui.nav, rail } }))}
        spaces={ws.spaces}
        activeSpace={space.id}
        agentsOf={(id) => agentEntries.filter((e) => e.spaceId === id && e.state !== "idle").map((e) => e.state)}
        sections={navSections}
        sectionState={ui.nav.sections ?? {}}
        onSectionChange={patchNavSection}
        onSelect={(id) => { setWs(W.selectSpace(latestWs, id)); drawer = null; }}
        onCreate={createSpace}
        onCreateSsh={() => (sshConnectOpen = true)}
        {sshStatuses}
        onChangeFolder={changeSpaceFolder}
        onRename={(id, name) => setWs(W.updateSpace(latestWs, id, (s) => ({ ...s, name })))}
        onClose={(id) => closeSpace(id)}
        onMove={(id, index) => setWs(W.moveSpace(latestWs, id, index))}
        onStep={(id, step) => setWs(W.stepSpace(latestWs, id, step))}
        onArchive={(id) => setWs(W.archiveSpace(latestWs, id, home))}
        onPickIcon={pickSpaceIcon}
        onPalette={() => { drawer = null; commands.run("palette.open"); }}
        onHide={() => commands.run("nav.toggle")}
        onSettings={openSettings}
        onResize={(width, rail = false) => saveUi({ ...ui, nav: { ...ui.nav, width, rail } })}
        spacesHeight={ui.nav.spacesHeight ?? null}
        onSpacesResize={(spacesHeight) => saveUi({ ...ui, nav: { ...ui.nav, spacesHeight } })}
      >
        {#snippet body(section, mode)}
          {#if section.key === "agents"}
            {#if mode !== "compact"}<AgentsView entries={agentListEntries.map((e) => ({ ...e, progress: e.host ? null : controlProgress[e.sessionId], report: reportOf(e.host, e.sessionId) }))} iconFor={agentIcon} onSelect={(entry) => { selectAgent(entry); drawer = null; }} hasBoards={(entry) => boardsOfAgent(entry).length > 0} onBoards={(entry) => { drawer = null; pickBoard(boardsOfAgent(entry), entry.spaceId); }} rail={mode === "rail"} />{/if}
          {:else}
            {#key pluginMountKey(section.plugin, space.host, sshStatuses)}
              <PluginSection {section} visible={navVisible} {mode} hooks={pluginHooks} header={headerFor(section.key)} />
            {/key}
          {/if}
        {/snippet}
      </NavSidebar>
    {/if}
    <div class="column">
    {#snippet bellButton()}
      <NoticeBell bind:this={noticeBell} notices={notices.notices} unseen={unseenNotices(notices.notices, seenNotice)} placeOf={(notice) => placeOf(ws, notice, labelFor)} onOpen={openNotice} onSeen={markNoticesSeen} onClear={() => invoke("notices_clear").then(loadNotices, (e) => (notice = String(e)))} compact={view.compact} />
    {/snippet}
    <TabBar
      bind:this={tabBar}
      onOpenSessions={detachedCount ? pickSession : null}
      bell={bellButton}
      webEntries={webMenu}
      {webServing}
      detachedCount={detachedCount}
      tabs={W.barTabs(space)}
      activeTab={mainTab.id}
      testing={testingBuild}
      {labelFor}
      iconOf={(t) => iconOfTab(t)}
      agentOf={tabAgent}
      onSelectTab={(id) => setWs(W.selectTab(ws, id))}
      onCloseTab={closeTab}
      onNewTab={() => commands.run("tab.new")}
      {launchOptions}
      agentIcon={agentIcon}
      onLaunchAgent={launchAgent}
      onMoveTab={(id, index) => setWs(W.moveTab(latestWs, id, index))}
      onRenameTab={(id, title) => setWs(W.renameTab(latestWs, id, title))}
      onRenameDone={() => focusTick++}
      gitCount={totalChangeCount(gitStatuses)}
      gitBranch={gitStatus?.branch ?? null}
      hasRepo={!!gitStatus}
      compact={view.compact}
      gitOpen={gitVisible}
      onToggleGit={() => commands.run("sidebar.right.toggle")}
      showLogo={!navVisible || view.compact}
      onShowNav={() => commands.run("nav.toggle")}
      editorMode={spUi.mode === "editor" && !view.compact}
      filesOpen={explorerVisible && leftView !== "skills" && leftView !== "boards"}
      onToggleFiles={() => commands.run("sidebar.left.toggle")}
      sideOpen={sideTab ? sideVisible : null}
      onToggleSide={() => commands.run("sidebar.pinned.toggle")}
    />
    {@render panelSwitcher(mainTab)}
    <ConnectionBar state={connection} onReload={reloadPage} />
    <div class="body">
    {#if explorerVisible}
      <Sidebar side="left" width={ui.left.width} place={leftPlace} onResize={(width) => saveUi({ ...ui, left: { ...ui.left, width } })}>
        {#snippet heading()}
          <ToolMenu heading label={leftViews.find((one) => one.active)?.label ?? ""} title={t("Elegir qué se ve aquí")} entries={leftViews} />
          {#if leftView === "skills" || leftView === "boards"}
            <button class="beside" title={t("Abrir en una pestaña")} aria-label={t("Abrir en una pestaña")} onclick={openLeftViewInTab}><Icon name="external" /></button>
          {/if}
        {/snippet}
        {#snippet placeActions()}
          {#if leftView === "explorer"}
            <button title={t("Colapsar todo")} onclick={() => explorer?.collapseAll()}><Icon name="collapse" /></button>
          {/if}
          {#if leftView === "explorer" || leftView === "skills"}
            <button
              class:on={spUi.gitFollow === "terminal"}
              aria-pressed={spUi.gitFollow === "terminal"}
              title={spUi.gitFollow === "terminal" ? t("Siguiendo a la terminal con foco (también en Cambios): clic para dejar de seguirla") : t("Seguir a la terminal con foco: muestra su carpeta aquí y su repositorio en Cambios")}
              onclick={toggleFollowTerminal}
            ><Icon name="terminal" /></button>
          {/if}
        {/snippet}
        {#snippet actions()}
          {#if leftView === "explorer" || leftView === "search"}
            <button aria-pressed={leftView === "search"} title={leftView === "search" ? t("Volver al explorador") : t("Buscar (Ctrl+Shift+F)")} class:on={leftView === "search"} onclick={() => (leftView === "search" ? showLeftView("explorer") : commands.run("search.open"))}><Icon name="search" /></button>
          {/if}
          {#if leftView === "explorer"}
            <button title={settings["explorer.showHidden"] ? t("Ocultar archivos ocultos") : t("Mostrar archivos ocultos")} onclick={() => commands.run("explorer.toggleHidden")}><Icon name={settings["explorer.showHidden"] ? "eye" : "eyeOff"} /></button>
            <button title={t("Nuevo archivo")} onclick={() => explorer?.newFile()}><Icon name="plus" /></button>
          {/if}
          {#if spUi.mode !== "editor" || view.compact}
            {#if leftView === "explorer" || leftView === "search"}<span class="sep"></span>{/if}
            <button title={t("Cerrar (Ctrl+Shift+E)")} onclick={() => { if (view.compact) drawer = null; else setSpaceUi({ filesOpen: false }); focusTick++; }}><Icon name="close" /></button>
          {/if}
        {/snippet}
        {#if leftView === "search"}
          <SearchView bind:this={searchView} root={space.cwd} remoteHost={space.host ?? null} model={searchModel} {iconsReady} onOpen={openFile} />
        {:else if leftView === "skills"}
          <SkillsView bind:this={skillsView} root={skillsFolder} remoteHost={space.host ?? null} onOpen={(path) => openFile(path)} />
        {:else if leftView === "boards"}
          {#key space.id}<BoardsView bind:this={boardsView} boards={space.host ? null : boardsOf(space)} shown={shownBoards} onOpen={(board) => openBoard(board)} onDelete={deleteBoard} />{/key}
        {:else}
        {#key `${space.id}\n${filesRoot}`}
          <!-- Following the terminal, Files is rooted at its folder; the Space's own open folders stay untouched. -->
          <Explorer
            bind:this={explorer}
            root={filesRoot}
            remoteHost={space.host ?? null}
            initialExpanded={filesFollowing ? [] : (space.explorer ?? [])}
            showHidden={settings["explorer.showHidden"]}
            exclude={settings["explorer.exclude"]}
            compact={settings["explorer.compactFolders"]}
            decorations={(path) => gitColors.get(path)}
            marks={controlMarks.filter((m) => m.spaceId === space.id)}
            onUnmark={(paths) => (controlMarks = removeMarks(controlMarks, paths))}
            {iconsReady}
            onExpandedChange={(paths) => !filesFollowing && setWs(W.updateSpace(ws, space.id, (s) => ({ ...s, explorer: paths })))}
            onOpen={(path) => openFile(path)}
            onOpenTerminal={openTerminalAt}
            onNotice={(text) => (notice = text)}
          />
        {/key}
        {/if}
      </Sidebar>
    {/if}
    <div class="work">
    <main bind:this={mainEl} data-drop-tab={mainTab.id}>
      {@render tabLayout(mainTab, "main")}
      {#if petting}
        <div class="mode">{t("Acariciar: pasa el mouse de un lado a otro sobre una mascota")} · <kbd>Esc</kbd> {t("salir")}</div>
      {/if}
      {#if resizeMode}
        <div class="mode">Resize · <kbd>←↓↑→</kbd> · <kbd>Esc</kbd> {t("salir")}</div>
      {/if}
      {#if palette}
        {#key palette}
          <Palette
            initial={palette.initial}
            picker={palette.picker ?? null}
            filesOnly={palette.filesOnly ?? false}
            files={fileSource(space.cwd, home, space.host ?? null)}
            onOpenFile={async (item) => {
              if (item.kind === "dir") return setWs(W.updateSpace(ws, space.id, (s) => ({ ...s, cwd: item.path, name: fileName(item.path), explorer: [] })));
              if (item.kind === "create") {
                const { dir, prefix } = { dir: item.path.slice(0, item.path.lastIndexOf("/")) || "/", prefix: item.path.split("/").pop() };
                try { await invoke("fs_create", { parent: dir, relative: prefix, dir: false, host: space.host ?? null }); } catch (e) { notice = String(e); return; }
              }
              openFile(item.path);
            }}
            commands={commands.list().filter((c) => !c.id.startsWith("pane.resize.") && c.id !== "pane.resizeMode.exit")}
            commandMru={paletteState.commandMru}
            chordFor={(id) => keymap.chordFor(id)}
            {ws}
            {switchIcon}
            titleOf={labelFor}
            {aliases}
            recentRuns={paletteState.recentRuns}
            onCommand={runCommand}
            onSwitch={switchTo}
            onRun={runInTerminal}
            onOpenLink={(url, where) => {
              if (where === "panel") openWebPanel({ url }, { isLink: true });
              else if (hasFeature("desktopApps")) browserDialog = { url, place: "browser" };
              else openUrl(url).catch((e) => (notice = String(e)));
            }}
            onClose={() => { palette = null; focusTick++; }}
          />
        {/key}
      {/if}
      {#if moves.length}
        <MovePanelMenu
          targets={moves}
          at={moveMenu.at}
          {labelFor}
          iconOf={iconOfTab}
          onPick={(target) => {
            setWs(W.movePanel(latestWs, moveMenu.panelId, target));
            moveMenu = null;
            focusTick++;
          }}
          onClose={() => { moveMenu = null; focusTick++; }}
        />
      {/if}
      {#if confirmDialog}
        <Confirm
          message={confirmDialog.message}
          detail={confirmDialog.detail}
          action={confirmDialog.action}
          secondary={confirmDialog.secondary ? { label: confirmDialog.secondary.label, run: () => { const c = confirmDialog; confirmDialog = null; c?.secondary?.run(); showNextConfirm(); } } : null}
          onConfirm={() => settleConfirm(true)}
          onCancel={() => settleConfirm(false)}
        />
      {/if}
      {#if browserDialog}
        <BrowserDialog
          url={browserDialog.url}
          place={browserDialog.place}
          current={browserDialog.panel?.state ?? null}
          last={stored(BROWSER_PANEL_KEY)}
          webPanels={parseWebPanels(settings["webPanels.list"])}
          onOpen={(choice) => { const { panel } = browserDialog; browserDialog = null; if (panel) changePanelBrowser(panel, choice); else openBrowserPanel(choice); }}
          onLaunch={(page) => { browserDialog = null; launchPage({ ...page, remember: true }); focusTick++; }}
          onWebPanel={(panel) => { browserDialog = null; openWebPanel(panel); }}
          onSave={(panel, replaces) => setSetting("webPanels.list", withWebPanel(settings["webPanels.list"], panel, replaces))}
          onDelete={(name) => setSetting("webPanels.list", withoutWebPanel(settings["webPanels.list"], name))}
          onClose={() => { browserDialog = null; focusTick++; }}
        />
      {/if}
      {#if exposeTarget}
        {#key exposeTarget.port}
          <WebServeModal {settings} target={exposeTarget} onClose={() => { exposeTarget = null; focusTick++; }} />
        {/key}
      {/if}
      {#if webServeOpen}
        <WebServeModal {settings} isPhone={webServePhone} onSetSetting={setSetting} onChange={(on) => (webServing = on)} onClose={() => { webServeOpen = false; webServePhone = false; focusTick++; }} />
      {/if}
      {#if handoff}
        <HandoffModal
          from={handoff}
          spaces={ws.spaces.filter((s) => !s.archived)}
          onDone={(target, line) => {
            handoff = null;
            setWs(W.addTerminalTab(latestWs ?? ws, target.id, { cwd: target.cwd, draft: line }));
            focusTick++;
          }}
          onClose={() => { handoff = null; focusTick++; }}
        />
      {/if}
      {#if sshConnectOpen}
        <SshConnectModal
          recents={recentRemotes}
          onConnected={(link) => {
            sshConnectOpen = false;
            sshStatuses = { ...sshStatuses, [link.host]: "connected" };
            createRemoteSpace(link);
          }}
          onClose={() => { sshConnectOpen = false; focusTick++; }}
        />
      {/if}
      {#if folderPicker}
        <FolderPicker
          title={folderPicker.title}
          action={folderPicker.action}
          host={folderPicker.host}
          home={folderPicker.home}
          start={folderPicker.start}
          {iconsReady}
          onPick={(dir) => { const p = folderPicker; folderPicker = null; p.run(dir); focusTick++; }}
          onClose={() => { folderPicker = null; focusTick++; }}
        />
      {/if}
      {#if askpassRequest}
        <AskpassModal request={askpassRequest} onClose={() => (askpassRequest = null)} />
      {/if}
      {#if controlNotice && !notice}
        <button class="notice" onclick={openControlNotice}>{controlNoticeText(controlNotice)}</button>
      {/if}
      {#if notice}
        <button class="notice" onclick={() => (notice = "")}>{notice}</button>
      {/if}
    </main>
    {#if sideVisible}
      <PinnedBar width={spUi.sideWidth} onResize={(sideWidth) => setSpaceUi({ sideWidth })}>
        {@render panelSwitcher(sideTab)}
        {@render tabLayout(sideTab, "side")}
      </PinnedBar>
    {/if}
    </div>
    {#if gitVisible && gitModel}
      <Sidebar side="right" width={ui.right.width} title="Git" subtitle={gitStatus?.root ?? space.cwd} onResize={(width) => saveUi({ ...ui, right: { ...ui.right, width } })}>
        {#snippet actions()}
          <button
            class:on={spUi.gitFollow === "terminal"}
            aria-pressed={spUi.gitFollow === "terminal"}
            title={spUi.gitFollow === "terminal" ? t("Mostrando el repositorio de la terminal con foco: clic para volver al del espacio") : t("Mostrar el repositorio de la terminal con foco")}
            onclick={toggleFollowTerminal}
          ><Icon name="terminal" /></button>
          <button title={t("Cerrar (Ctrl+Shift+G)")} onclick={() => commands.run("sidebar.right.toggle")}><Icon name="close" /></button>
        {/snippet}
        {#key space.id}
        <GitPanel
          status={gitStatus}
          statuses={gitStatuses}
          addedRepos={space.gitRepos ?? []}
          spaceCwd={space.cwd}
          followHint={shownGit.outside && shownGit.status ? t("La terminal con foco no está en un repositorio: se muestra el del espacio.") : null}
          scanDepth={settings["git.scanDepth"]}
          scanning={gitScanning}
          remoteHost={space.host ?? null}
          model={gitModel}
          {gitTick}
          {iconsReady}
          onSelectRepo={selectGitRepo}
          onAddRepo={addGitRepo}
          onRemoveRepo={removeGitRepo}
          onScanRepos={scanGitRepos}
          onOpenDiff={(item) => openDiff({ root: gitStatus.root, path: item.path, orig: item.entry.orig, staged: item.staged })}
          onOpenCommitFile={(commit, file) => openDiff({ root: gitStatus.root, path: file.path, orig: file.orig, commit: commit.hash, short: commit.short })}
          onOpenCompareFile={({ base, head, threeDot, file }) => openDiff({ root: gitStatus.root, path: file.path, orig: file.orig, baseRef: base, headRef: head, threeDot })}
          onOpenCompareMultiDiff={({ base, head, threeDot }) => openDiff({ root: gitStatus.root, multi: true, baseRef: base, headRef: head, threeDot })}
          onOpenPrFile={(pr, file) => openDiff({ root: gitStatus.root, path: file.path, orig: file.orig, baseRef: pr.baseRefOid || null, headRef: pr.headRefOid || null, threeDot: true, prNumber: pr.number, prUrl: pr.url })}
          onOpenPrMultiDiff={(pr) => openDiff({ root: gitStatus.root, multi: true, baseRef: pr.baseRefOid || null, headRef: pr.headRefOid || null, threeDot: true, prNumber: pr.number, prTitle: pr.title, prUrl: pr.url })}
          onOpenFile={(path) => openFile(path)}
          onRefresh={() => refreshGit(0)}
          onNotice={(text) => (notice = text)}
          onConfirm={askConfirm}
        />
        {/key}
      </Sidebar>
    {/if}
    </div>
    {#if !view.keyboard}
    <StatusBar
      spaceName={space.name}
      spacePath={space.cwd}
      branch={gitStatus?.branch ?? null}
      agents={agentEntries.filter((e) => e.state !== "idle").length}
      waiting={agentEntries.filter((e) => e.state === "waiting").length}
      paletteChord={keymap.chordFor("palette.open") ?? ""}
      onToggleGit={() => commands.run("sidebar.right.toggle")}
      onPalette={() => commands.run("palette.open")}
      {update}
      onUpdate={() => (update?.state === "ready" ? restart() : installUpdate())}
    />
    {/if}
    </div>
    {#if settings["pets.enabled"] && tilesets.length}
      <TileLayer {tilesets} {world} {platforms} scale={tileScale} {structures} onSaveStructure={saveStructure} onDeleteStructure={deleteStructure} building={building && settings["pets.enabled"]} paused={!!confirmDialog || !!palette} canUndo={worldHistory.past.length > 0} canRedo={worldHistory.future.length > 0} onPaint={setWorld} onEdit={recordWorld} onUndo={() => stepWorld(undo)} onRedo={() => stepWorld(redo)} onExit={() => { building = false; focusTick++; }} onClear={clearWorld} />
    {/if}
    {#if settings["pets.enabled"] && petKinds.size}
      <PetLayer
        kinds={drawnKinds}
        {pets}
        tileFloors={petFloors}
        {food}
        {rest}
        scale={tileScale}
        {petting}
        paused={!!confirmDialog || !!palette}
        moods={petMoods}
        agents={petAgentNames}
        onLink={pickAgentFor}
        onUnlink={(id) => setPets(linkPet(pets, id, null))}
        onOpenAgent={(id) => petAgents[id] && selectAgent(petAgents[id])}
        cue={petCue}
        onPettingEnd={() => { petting = false; focusTick++; }}
        onEat={eatFood}
        onMove={(id, x, y) => setPets(movePet(pets, id, x, y))}
        onRename={(id, name) => setPets(renamePet(pets, id, name))}
        onRemove={(id) => setPets(removePet(pets, id))}
      />
    {/if}
  {/if}
</div>

<style>
  .window { position: relative; display: flex; height: 100%; background: var(--bg-app); }
  .column { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .body { flex: 1; min-height: 0; display: flex; gap: var(--gap); padding: 0 var(--gap); }
  .scrim { position: absolute; inset: 0; z-index: 39; padding: 0; border: 0; background: rgb(0 0 0 / 0.45); }
  /* The compact view's sidebars slide over the panel instead of taking its width. */
  .window.compact :global(aside.nav), .window.compact :global(aside.sidebar) { position: absolute; top: 0; bottom: 0; z-index: 40; width: min(88%, 380px) !important; border-radius: 0; box-shadow: var(--shadow-pop); }
  .window.compact :global(aside.nav), .window.compact :global(aside.left) { left: 0; }
  .window.compact :global(aside.right) { right: 0; }
  .window.compact :global(aside.pinned) { margin: 0; background: var(--bg-app); }
  .window.compact :global(aside > .grip) { display: none; }
  /* Layout cards inset themselves by half a gap; the negative margin keeps outer edges one gap from the sidebars. */
  .work { flex: 1; min-width: 0; min-height: 0; display: flex; gap: var(--gap); }
  main { flex: 1; min-width: 0; position: relative; min-height: 0; margin: calc(var(--gap) / -2); }
  .mode { position: absolute; left: 50%; top: 10px; transform: translateX(-50%); white-space: nowrap; max-width: calc(100% - 24px); overflow: hidden; text-overflow: ellipsis; box-sizing: border-box; padding: 4px 12px; border-radius: var(--radius-ctl); background: var(--accent); color: var(--accent-fg); z-index: 5; pointer-events: none; }
  .notice { position: absolute; right: 12px; bottom: 12px; max-width: 480px; padding: 8px 12px; border-radius: var(--radius-ctl); box-shadow: var(--shadow-pop); background: var(--bg-raised); border: 1px solid var(--warning); color: var(--fg); text-align: left; cursor: pointer; z-index: 5; }
  kbd { font-family: var(--font-mono); font-size: 11px; }
  :global(.waiting-dot) { display: inline-block; vertical-align: top; width: 6px; height: 6px; border-radius: 50%; background: var(--warning); margin-left: -2px; }
</style>
