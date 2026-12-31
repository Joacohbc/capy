// Pure workspace operations: Space → Tab → split tree. Every function returns a new workspace.
import { savedPanels } from "@/browser/webPanels.js";
import { findPanel, insertBeside, newId, panel, panels, remove, sanitize, split, swap } from "@/layout/model.js";
import { cleanSshHost } from "@/remote/remote.js";

export const WORKSPACE_VERSION = 1;
export const MAX_CLOSED_TABS = 10;
export const MAX_MRU = 20;
export const MAX_TAB_TITLE = 80;
export const MAX_SPACE_GIT_REPOS = 64;
export const DEFAULT_SPACE_UI = Object.freeze({
  mode: "normal",
  filesOpen: true,
  leftView: "explorer",
  gitOpen: false,
  gitFollow: "space",
});
/** Which repository Changes shows: the Space's (chosen in its repo menu) or the one of the focused terminal's folder. */
export const GIT_FOLLOW = ["space", "terminal"];

function cleanSpaceUi(raw) {
  if (!raw || typeof raw !== "object") return null;
  const out = {};
  if (raw.mode === "editor" || raw.mode === "normal") out.mode = raw.mode;
  if (typeof raw.filesOpen === "boolean") out.filesOpen = raw.filesOpen;
  if (raw.leftView === "explorer" || raw.leftView === "search") out.leftView = raw.leftView;
  if (typeof raw.gitOpen === "boolean") out.gitOpen = raw.gitOpen;
  if (GIT_FOLLOW.includes(raw.gitFollow)) out.gitFollow = raw.gitFollow;
  return Object.keys(out).length ? out : null;
}

/** Resolves a space's UI toggles (Files, Editor mode, Changes), falling back to global ui then defaults. */
export function spaceUi(space, fallback = null) {
  const fb = fallback ?? {};
  const mode = space?.ui?.mode;
  return {
    mode: mode === "editor" || mode === "normal"
      ? mode
      : (fb.mode === "editor" ? "editor" : DEFAULT_SPACE_UI.mode),
    filesOpen: typeof space?.ui?.filesOpen === "boolean"
      ? space.ui.filesOpen
      : (typeof fb.left?.open === "boolean" ? fb.left.open : DEFAULT_SPACE_UI.filesOpen),
    leftView: space?.ui?.leftView === "search" || space?.ui?.leftView === "explorer"
      ? space.ui.leftView
      : (fb.left?.view === "search" ? "search" : DEFAULT_SPACE_UI.leftView),
    gitOpen: typeof space?.ui?.gitOpen === "boolean"
      ? space.ui.gitOpen
      : (typeof fb.right?.open === "boolean" ? fb.right.open : DEFAULT_SPACE_UI.gitOpen),
    gitFollow: GIT_FOLLOW.includes(space?.ui?.gitFollow) ? space.ui.gitFollow : DEFAULT_SPACE_UI.gitFollow,
  };
}

/** Updates a single space's UI toggles without affecting other spaces. */
export function updateSpaceUi(ws, spaceId, patch, fallback = null) {
  const space = ws.spaces.find((s) => s.id === spaceId);
  const valid = cleanSpaceUi(patch);
  if (!space || !valid) return ws;
  const next = { ...spaceUi(space, fallback), ...valid };
  const prev = space.ui;
  if (prev && Object.keys(DEFAULT_SPACE_UI).every((k) => prev[k] === next[k])) return ws;
  return mapSpace(ws, spaceId, (s) => ({ ...s, ui: next }));
}

function cleanRepoPath(path) {
  if (typeof path !== "string") return null;
  const trimmed = path.trim();
  if (!trimmed) return null;
  return trimmed.length > 1 ? trimmed.replace(/\/+$/, "") : trimmed;
}

function cleanGitRepos(repos) {
  if (!Array.isArray(repos)) return [];
  const seen = new Set();
  const out = [];
  for (const r of repos) {
    const clean = cleanRepoPath(r);
    if (!clean || seen.has(clean)) continue;
    seen.add(clean);
    out.push(clean);
    if (out.length >= MAX_SPACE_GIT_REPOS) break;
  }
  return out;
}

function cleanTabTitle(title) {
  if (typeof title !== "string") return null;
  const cleaned = title.replace(/[\r\n\t]+/g, " ").trim().slice(0, MAX_TAB_TITLE).trim();
  return cleaned || null;
}

export function terminalPanel(cwd, sessionId = null) {
  return panel("terminal", { cwd, sessionId });
}

export function newTab(cwd, title = null) {
  const first = terminalPanel(cwd);
  return { id: newId("t"), title, tree: first, focus: first.id, zoom: false };
}

export function updateTabById(ws, tabId, fn) {
  return { ...ws, spaces: ws.spaces.map((s) => ({ ...s, tabs: s.tabs.map((t) => (t.id === tabId ? fn(t) : t)) })) };
}

/** Adds a tab to a Space without selecting the tab or the Space: after `afterId`, or at the end. */
export function addTabBehind(ws, spaceId, tab, afterId = null) {
  return mapSpace(ws, spaceId, (s) => {
    const at = s.tabs.findIndex((t) => t.id === afterId);
    const index = at < 0 ? s.tabs.length : at + 1;
    return { ...s, tabs: [...s.tabs.slice(0, index), tab, ...s.tabs.slice(index)], mru: [...s.mru, tab.id] };
  });
}

/** A new tab in `spaceId` with one terminal panel of `state` (`cwd`, `draft`…), selected. */
export function addTerminalTab(ws, spaceId, state) {
  if (!ws.spaces.some((s) => s.id === spaceId)) return ws;
  const first = panel("terminal", state);
  return addTab(selectSpace(ws, spaceId), { id: newId("t"), title: null, tree: first, focus: first.id, zoom: false });
}

export function newSpace(name, cwd, host = null) {
  const tab = newTab(cwd);
  const cleanHost = cleanSshHost(host);
  return {
    id: newId("w"),
    name,
    cwd,
    ...(cleanHost ? { host: cleanHost } : {}),
    tabs: [tab],
    activeTab: tab.id,
    mru: [tab.id],
    explorer: [],
    ui: { ...DEFAULT_SPACE_UI },
  };
}

export function emptyWorkspace(home) {
  const space = newSpace("main", home);
  return { version: WORKSPACE_VERSION, spaces: [space], activeSpace: space.id, closedTabs: [] };
}

export const activeSpace = (ws) => ws.spaces.find((s) => s.id === ws.activeSpace) ?? ws.spaces[0];
export const activeTab = (ws) => {
  const space = activeSpace(ws);
  return space.tabs.find((t) => t.id === space.activeTab) ?? space.tabs[0];
};

function mapSpace(ws, spaceId, fn) {
  return { ...ws, spaces: ws.spaces.map((s) => (s.id === spaceId ? fn(s) : s)) };
}

function mapActiveTab(ws, fn) {
  const space = activeSpace(ws);
  return mapSpace(ws, space.id, (s) => ({ ...s, tabs: s.tabs.map((t) => (t.id === s.activeTab ? fn(t) : t)) }));
}

function touchMru(mru, tabId) {
  return [tabId, ...mru.filter((id) => id !== tabId)].slice(0, MAX_MRU);
}

export function updateTab(ws, fn) {
  return mapActiveTab(ws, fn);
}

/** Sets a custom title on a tab (trimmed and capped), or resets to automatic when blank/null. */
export function renameTab(ws, tabId, title) {
  const space = ws.spaces.find((s) => s.tabs.some((t) => t.id === tabId));
  if (!space) return ws;
  const next = cleanTabTitle(title);
  const current = space.tabs.find((t) => t.id === tabId);
  if (current.title === next) return ws;
  return mapSpace(ws, space.id, (s) => ({
    ...s,
    tabs: s.tabs.map((t) => (t.id === tabId ? { ...t, title: next } : t)),
  }));
}

export function selectTab(ws, tabId) {
  const space = ws.spaces.find((s) => s.tabs.some((t) => t.id === tabId));
  if (!space) return ws;
  return selectSpace(mapSpace(ws, space.id, (s) => ({ ...s, activeTab: tabId, mru: touchMru(s.mru, tabId) })), space.id);
}

export function addTab(ws, tab) {
  const space = activeSpace(ws);
  const index = space.tabs.findIndex((t) => t.id === space.activeTab);
  const withTab = mapSpace(ws, space.id, (s) => {
    const tabs = [...s.tabs];
    tabs.splice(index + 1, 0, tab);
    return { ...s, tabs };
  });
  return selectTab(withTab, tab.id);
}

/** Moves a tab to its final position within its space; active tab, mru and panel state stay. */
export function moveTab(ws, tabId, toIndex) {
  const space = ws.spaces.find((s) => s.tabs.some((t) => t.id === tabId));
  if (!space) return ws;
  const from = space.tabs.findIndex((t) => t.id === tabId);
  const to = Math.max(0, Math.min(toIndex, space.tabs.length - 1));
  if (from === to) return ws;
  return mapSpace(ws, space.id, (s) => {
    const tabs = [...s.tabs];
    const [tab] = tabs.splice(from, 1);
    tabs.splice(to, 0, tab);
    return { ...s, tabs };
  });
}

/** Closes a tab, remembering its layout (without live sessions) for `reopenTab`. */
export function closeTab(ws, tabId) {
  const space = ws.spaces.find((s) => s.tabs.some((t) => t.id === tabId));
  if (!space) return ws;
  const tab = space.tabs.find((t) => t.id === tabId);
  const closed = [{ spaceId: space.id, host: space.host ?? null, tab: forgetSessions(tab) }, ...ws.closedTabs].slice(0, MAX_CLOSED_TABS);
  const remaining = space.tabs.filter((t) => t.id !== tabId);
  if (remaining.length === 0) {
    const fresh = newTab(space.cwd);
    return { ...mapSpace(ws, space.id, (s) => ({ ...s, tabs: [fresh], activeTab: fresh.id, mru: [fresh.id] })), closedTabs: closed };
  }
  const mru = space.mru.filter((id) => id !== tabId);
  const index = space.tabs.findIndex((t) => t.id === tabId);
  const next = space.activeTab === tabId ? (mru.find((id) => remaining.some((t) => t.id === id)) ?? remaining[Math.max(0, index - 1)].id) : space.activeTab;
  return { ...mapSpace(ws, space.id, (s) => ({ ...s, tabs: remaining, activeTab: next, mru })), closedTabs: closed };
}

export function reopenTab(ws) {
  const [last, ...rest] = ws.closedTabs;
  if (!last) return ws;
  const wantHost = last.host ?? null;
  const exact = ws.spaces.find((s) => s.id === last.spaceId && (s.host ?? null) === wantHost);
  const sameHost = exact ?? ws.spaces.find((s) => (s.host ?? null) === wantHost);
  if (!sameHost) return { ...ws, closedTabs: rest };
  return addTab({ ...ws, activeSpace: sameHost.id, closedTabs: rest }, last.tab);
}

function forgetSessions(tab) {
  const strip = (node) =>
    node.type === "panel"
      ? { ...node, state: { ...node.state, sessionId: null } }
      : { ...node, a: strip(node.a), b: strip(node.b) };
  return { ...tab, tree: strip(tab.tree) };
}

export function cycleMru(ws, step) {
  const space = activeSpace(ws);
  const order = space.mru.filter((id) => space.tabs.some((t) => t.id === id));
  for (const t of space.tabs) if (!order.includes(t.id)) order.push(t.id);
  if (order.length < 2) return ws;
  const pos = order.indexOf(space.activeTab);
  const next = order[(pos + step + order.length) % order.length];
  return mapSpace(ws, space.id, (s) => ({ ...s, activeTab: next }));
}

export function gotoTab(ws, n) {
  const tabs = activeSpace(ws).tabs;
  const tab = n >= 9 ? tabs[tabs.length - 1] : tabs[n - 1];
  return tab ? selectTab(ws, tab.id) : ws;
}

export function addSpace(ws, name, cwd, host = null) {
  const space = newSpace(name, cwd, host);
  return { ...ws, spaces: [...ws.spaces, space], activeSpace: space.id };
}

/** Removes a space; the last one is replaced by a fresh space so the window is never empty. */
export function removeSpace(ws, spaceId, home) {
  const index = ws.spaces.findIndex((s) => s.id === spaceId);
  if (index < 0) return ws;
  const remaining = ws.spaces.filter((s) => s.id !== spaceId);
  const closedTabs = ws.closedTabs.filter((c) => c.spaceId !== spaceId);
  if (!remaining.length) {
    const fresh = newSpace("main", home);
    return { ...ws, spaces: [fresh], activeSpace: fresh.id, closedTabs };
  }
  const active = ws.activeSpace === spaceId ? remaining[Math.max(0, index - 1)].id : ws.activeSpace;
  return { ...ws, spaces: remaining, activeSpace: active, closedTabs };
}

/** Moves a space to another position in the rail. */
export function moveSpace(ws, spaceId, toIndex) {
  const spaces = ws.spaces.filter((s) => s.id !== spaceId);
  const space = ws.spaces.find((s) => s.id === spaceId);
  if (!space) return ws;
  spaces.splice(Math.max(0, Math.min(toIndex, spaces.length)), 0, space);
  return { ...ws, spaces };
}

export function updateSpace(ws, spaceId, fn) {
  return mapSpace(ws, spaceId, fn);
}

/** Cycles through the spaces shown in the sidebar; archived ones are skipped. */
export function cycleSpace(ws, step) {
  const shown = ws.spaces.filter((s) => !s.archived || s.id === ws.activeSpace);
  const i = shown.findIndex((s) => s.id === ws.activeSpace);
  const next = shown[(i + step + shown.length) % shown.length];
  return { ...ws, activeSpace: next.id };
}

/** Makes a space active; opening an archived space brings it back to the sidebar. */
export function selectSpace(ws, spaceId) {
  if (!ws.spaces.some((s) => s.id === spaceId)) return ws;
  return { ...mapSpace(ws, spaceId, ({ archived, ...rest }) => rest), activeSpace: spaceId };
}

/**
 * Hides a space from the sidebar without closing it: its terminals and agents keep running.
 * When it was active, the nearest shown space takes over (a fresh one if every space is archived).
 */
export function archiveSpace(ws, spaceId, home) {
  const index = ws.spaces.findIndex((s) => s.id === spaceId);
  if (index < 0) return ws;
  const next = mapSpace(ws, spaceId, (s) => ({ ...s, archived: true }));
  if (ws.activeSpace !== spaceId) return next;
  const shown = next.spaces.filter((s) => !s.archived);
  if (!shown.length) {
    const fresh = newSpace("main", home);
    return { ...next, spaces: [...next.spaces, fresh], activeSpace: fresh.id };
  }
  const before = next.spaces.slice(0, index).filter((s) => !s.archived);
  return { ...next, activeSpace: (before[before.length - 1] ?? shown[0]).id };
}

/** Moves a space one place up (`-1`) or down (`1`) among the shown spaces. */
export function stepSpace(ws, spaceId, step) {
  const shown = ws.spaces.filter((s) => !s.archived);
  const i = shown.findIndex((s) => s.id === spaceId);
  const neighbor = shown[i + step];
  if (i < 0 || !neighbor) return ws;
  const a = ws.spaces.findIndex((s) => s.id === spaceId);
  const b = ws.spaces.findIndex((s) => s.id === neighbor.id);
  const spaces = [...ws.spaces];
  [spaces[a], spaces[b]] = [spaces[b], spaces[a]];
  return { ...ws, spaces };
}

/** Inserts `newPanel` next to the focused panel and focuses it. */
export function splitFocused(ws, newPanel, dir) {
  return mapActiveTab(ws, (t) => ({ ...t, tree: split(t.tree, t.focus, newPanel, dir), focus: newPanel.id, zoom: false }));
}

/** Removes a panel from the active tab. Returns `{ ws, tabClosed }`; closing the last panel closes the tab. */
export function closePanel(ws, panelId) {
  const tab = activeTab(ws);
  const tree = remove(tab.tree, panelId);
  if (!tree) return { ws: closeTab(ws, tab.id), tabClosed: true };
  const focus = tab.focus === panelId || !findPanel(tree, tab.focus) ? panels(tree)[0].id : tab.focus;
  const { [panelId]: _, ...rest } = tab.floats ?? {};
  // A tab with only floating panels left has nothing to float over: dock them all back.
  const floats = panels(tree).every((p) => rest[p.id]) ? {} : rest;
  return { ws: mapActiveTab(ws, (t) => ({ ...t, tree, focus, zoom: false, floats })), tabClosed: false };
}

/** Moves a panel into another tab of the same space (split along `dir` next to that tab's focus). */
export function movePanelToTab(ws, panelId, targetTabId, dir = "row") {
  const source = activeTab(ws);
  const moving = findPanel(source.tree, panelId);
  if (!moving || source.id === targetTabId) return ws;
  const space = activeSpace(ws);
  if (!space.tabs.some((t) => t.id === targetTabId)) return ws;
  const rest = remove(source.tree, panelId);
  const tabs = space.tabs
    .map((t) => {
      if (t.id === targetTabId) return { ...t, tree: split(t.tree, t.focus, moving, dir), focus: moving.id, zoom: false };
      if (t.id === source.id) return rest ? { ...t, tree: rest, focus: panels(rest)[0].id, zoom: false } : null;
      return t;
    })
    .filter(Boolean);
  const moved = mapSpace(ws, space.id, (s) => ({ ...s, tabs, mru: s.mru.filter((id) => tabs.some((t) => t.id === id)) }));
  return selectTab(moved, targetTabId);
}

/**
 * Moves a panel of the active tab by drag and drop. `target` is one of:
 * { kind: "panel", panelId, side } (side: left/right/top/bottom, or "center" to swap),
 * { kind: "tab", tabId } (any space), { kind: "newTab", spaceId } or { kind: "space", spaceId }
 * (that space's active tab). A tab left empty disappears; a space left without tabs gets a new
 * terminal tab. Panels keep their id and state, so a terminal keeps its session.
 */
export function movePanel(ws, panelId, target) {
  const source = activeTab(ws);
  const moving = findPanel(source.tree, panelId);
  if (!moving) return ws;
  const { [panelId]: _, ...floats } = source.floats ?? {};

  if (target.kind === "panel") {
    if (target.panelId === panelId || !findPanel(source.tree, target.panelId)) return ws;
    if (target.side === "center") return mapActiveTab(ws, (t) => ({ ...t, tree: swap(t.tree, panelId, target.panelId), focus: panelId, zoom: false }));
    const rest = remove(source.tree, panelId);
    return mapActiveTab(ws, (t) => ({ ...t, tree: insertBeside(rest, target.panelId, moving, target.side), focus: panelId, zoom: false, floats }));
  }

  const destSpace = target.kind === "tab" ? ws.spaces.find((s) => s.tabs.some((t) => t.id === target.tabId)) : ws.spaces.find((s) => s.id === target.spaceId);
  if (!destSpace) return ws;
  const destTabId = target.kind === "tab" ? target.tabId : target.kind === "space" ? destSpace.activeTab : null;
  if (destTabId === source.id) return ws;
  const sourceSpace = activeSpace(ws);
  if ((sourceSpace.host ?? null) !== (destSpace.host ?? null)) return ws;
  const rest = remove(source.tree, panelId);

  let next = mapSpace(ws, sourceSpace.id, (s) => {
    let tabs = s.tabs.map((t) => (t.id !== source.id ? t : rest ? { ...t, tree: rest, focus: findPanel(rest, t.focus) ? t.focus : panels(rest)[0].id, zoom: false, floats } : null)).filter(Boolean);
    if (!tabs.length) tabs = [newTab(s.cwd)];
    const activeTab = tabs.some((t) => t.id === s.activeTab) ? s.activeTab : tabs[0].id;
    return { ...s, tabs, activeTab, mru: s.mru.filter((id) => tabs.some((t) => t.id === id)) };
  });

  if (destTabId) {
    next = mapSpace(next, destSpace.id, (s) => ({ ...s, tabs: s.tabs.map((t) => (t.id === destTabId ? { ...t, tree: split(t.tree, t.focus, moving, "row"), focus: moving.id, zoom: false } : t)) }));
    return selectTab(next, destTabId);
  }
  const tab = { ...newTab(destSpace.cwd), tree: moving, focus: moving.id };
  next = mapSpace(next, destSpace.id, (s) => ({ ...s, tabs: [...s.tabs, tab] }));
  return selectTab(next, tab.id);
}

export function addSpaceGitRepos(ws, spaceId, repos) {
  const space = ws.spaces.find((s) => s.id === spaceId);
  if (!space) return ws;
  const next = cleanGitRepos([...(space.gitRepos ?? []), ...(Array.isArray(repos) ? repos : [])]);
  const prev = space.gitRepos ?? [];
  if (next.length === prev.length && next.every((r, i) => r === prev[i])) return ws;
  return mapSpace(ws, spaceId, (s) => ({
    ...s,
    gitRepos: next,
    ...(s.activeGitRepo ? {} : next.length ? { activeGitRepo: next[0] } : {}),
  }));
}

export function removeSpaceGitRepo(ws, spaceId, repoPath) {
  const space = ws.spaces.find((s) => s.id === spaceId);
  const clean = cleanRepoPath(repoPath);
  if (!space || !clean || !(space.gitRepos ?? []).includes(clean)) return ws;
  const next = (space.gitRepos ?? []).filter((r) => r !== clean);
  return mapSpace(ws, spaceId, (s) => {
    const { gitRepos: _g, activeGitRepo: _a, ...rest } = s;
    const active = s.activeGitRepo === clean ? (next[0] ?? null) : (s.activeGitRepo ?? null);
    return {
      ...rest,
      ...(next.length ? { gitRepos: next } : {}),
      ...(active ? { activeGitRepo: active } : {}),
    };
  });
}

export function setSpaceActiveGitRepo(ws, spaceId, repoPath) {
  const space = ws.spaces.find((s) => s.id === spaceId);
  if (!space) return ws;
  const next = cleanRepoPath(repoPath);
  if ((space.activeGitRepo ?? null) === next) return ws;
  return mapSpace(ws, spaceId, (s) => {
    const { activeGitRepo: _a, ...rest } = s;
    return next ? { ...rest, activeGitRepo: next } : rest;
  });
}

export function serialize(ws) {
  return JSON.stringify(ws, savedPanels(false));
}

/** Sanitizes one saved Space (from `workspace.json` or its host); null when nothing usable is left. */
export function cleanSpace(s, home) {
  if (!s || typeof s !== "object") return null;
  const tabs = (Array.isArray(s.tabs) ? s.tabs : [])
    .map((t) => {
      const tree = sanitize(t.tree);
      if (!tree) return null;
      const focus = findPanel(tree, t.focus) ? t.focus : panels(tree)[0].id;
      return { id: String(t.id ?? newId("t")), title: cleanTabTitle(t.title), tree, focus, zoom: Boolean(t.zoom) };
    })
    .filter(Boolean);
  if (!tabs.length) return null;
  const activeTab = tabs.some((t) => t.id === s.activeTab) ? s.activeTab : tabs[0].id;
  const mru = (Array.isArray(s.mru) ? s.mru : []).filter((id) => tabs.some((t) => t.id === id));
  const explorer = (Array.isArray(s.explorer) ? s.explorer : []).filter((p) => typeof p === "string").slice(0, 256);
  const host = cleanSshHost(s.host);
  const gitRepos = cleanGitRepos(s.gitRepos);
  const activeGitRepo = cleanRepoPath(s.activeGitRepo);
  const ui = cleanSpaceUi(s.ui);
  return {
    id: String(s.id ?? newId("w")),
    name: String(s.name ?? "space"),
    cwd: typeof s.cwd === "string" && s.cwd ? s.cwd : home,
    ...(host ? { host } : {}),
    ...(typeof s.icon === "string" && s.icon ? { icon: s.icon } : {}),
    ...(s.archived === true ? { archived: true } : {}),
    ...(gitRepos.length ? { gitRepos } : {}),
    ...(activeGitRepo ? { activeGitRepo } : {}),
    ...(ui ? { ui } : {}),
    tabs,
    activeTab,
    mru,
    explorer,
  };
}

/** Parses a saved workspace; anything malformed falls back to an empty one rooted at `home`. */
export function deserialize(json, home) {
  let raw;
  try {
    raw = JSON.parse(json);
  } catch {
    return emptyWorkspace(home);
  }
  if (!raw || raw.version !== WORKSPACE_VERSION || !Array.isArray(raw.spaces)) return emptyWorkspace(home);
  const spaces = raw.spaces
    .map((s) => cleanSpace(s, home))
    .filter(Boolean);
  if (!spaces.length) return emptyWorkspace(home);
  const active = spaces.some((s) => s.id === raw.activeSpace) ? raw.activeSpace : spaces[0].id;
  const closedTabs = (Array.isArray(raw.closedTabs) ? raw.closedTabs : []).slice(0, MAX_CLOSED_TABS);
  return { version: WORKSPACE_VERSION, spaces, activeSpace: active, closedTabs };
}

/**
 * Open file panels with unsaved changes, by the editors' dirty flags. A flag set back to false
 * after a save, or left behind by a panel that no longer exists, does not count.
 */
export function unsavedPanels(ws, dirty) {
  return ws.spaces.flatMap((space) =>
    space.tabs.flatMap((tab) => panels(tab.tree).filter((p) => dirty[p.id]).map((p) => ({ space, tab, panel: p }))),
  );
}

/**
 * Three-way merge of one Space's layout (D41). `remote` is the copy on the Space's host, `base`
 * the last copy this client and the host agreed on (null if unknown), `keep` the ids of panels
 * with unsaved buffers here.
 *
 * The host's structure wins. What this client added since `base` survives: a whole new tab as is,
 * a new panel inside an existing tab in an extra tab titled `rescuedTitle`. A panel the other device closed is
 * dropped unless it has unsaved changes here. Active tab and view toggles stay this client's.
 */
export function mergeSpace(local, remote, base = null, keep = new Set(), rescuedTitle = null) {
  const remoteTabIds = new Set(remote.tabs.map((t) => t.id));
  const remotePanelIds = new Set(remote.tabs.flatMap((t) => panels(t.tree).map((p) => p.id)));
  const baseTabIds = new Set((base?.tabs ?? []).map((t) => t.id));
  const basePanelIds = new Set((base?.tabs ?? []).flatMap((t) => panels(t.tree).map((p) => p.id)));
  const isOurs = (p) => !remotePanelIds.has(p.id) && (!basePanelIds.has(p.id) || keep.has(p.id));

  const addedTabs = [];
  const rescued = [];
  for (const tab of local.tabs) {
    if (remoteTabIds.has(tab.id)) {
      rescued.push(...panels(tab.tree).filter(isOurs));
      continue;
    }
    if (!baseTabIds.has(tab.id)) {
      const tree = panels(tab.tree).filter((p) => remotePanelIds.has(p.id)).reduce((t, p) => (t ? remove(t, p.id) : t), tab.tree);
      if (tree) addedTabs.push({ ...tab, tree, focus: findPanel(tree, tab.focus) ? tab.focus : panels(tree)[0].id });
      continue;
    }
    rescued.push(...panels(tab.tree).filter((p) => keep.has(p.id) && !remotePanelIds.has(p.id)));
  }

  // Floating panels are this client's view: kept for tabs both sides have, if the panel still is.
  const localFloats = new Map(local.tabs.map((t) => [t.id, t.floats]));
  const withFloats = (tab) => {
    const floats = Object.fromEntries(Object.entries(localFloats.get(tab.id) ?? {}).filter(([id]) => findPanel(tab.tree, id)));
    return Object.keys(floats).length && panels(tab.tree).some((p) => !floats[p.id]) ? { ...tab, floats } : tab;
  };
  const tabs = [...remote.tabs.map(withFloats), ...addedTabs];
  if (rescued.length) {
    const [first, ...rest] = rescued;
    const tree = rest.reduce((t, p, i) => split(t, rescued[i].id, p, "row"), first);
    tabs.push({ id: newId("t"), title: rescuedTitle, tree, focus: first.id, zoom: false });
  }
  const hasTab = (id) => tabs.some((t) => t.id === id);
  const activeTab = hasTab(local.activeTab) ? local.activeTab : hasTab(remote.activeTab) ? remote.activeTab : tabs[0].id;
  const mru = [...new Set([...(local.mru ?? []), ...(remote.mru ?? [])])].filter(hasTab).slice(0, MAX_MRU);
  // Where the Space runs is this client's: the host's copy never moves it to another machine.
  const { host: _h, ...shared } = remote;
  return { ...shared, id: local.id, ...(local.host ? { host: local.host } : {}), ...(local.ui ? { ui: local.ui } : {}), tabs, activeTab, mru };
}

/**
 * The last panel of that kind that an agent opened from a local terminal → `{ tab, panel }`. Ids sort
 * by age: opening a closed tab again can bring back an older one, which is no longer the one that counts.
 */
export function lastPanelOf(ws, kind, terminal) {
  let last = null;
  for (const tab of ws.spaces.filter((s) => !s.host).flatMap((s) => s.tabs)) {
    for (const panel of panels(tab.tree)) {
      if (panel.kind === kind && panel.state.terminal === terminal && !(last?.panel.state.id >= panel.state.id)) last = { tab, panel };
    }
  }
  return last;
}
