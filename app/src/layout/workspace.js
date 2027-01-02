// Pure workspace operations: Space → Tab → split tree. Every function returns a new workspace.
import { savedPanels } from "@/browser/webPanels.js";
import { boardsOf, cleanBoards, cleanDeleted, dropBoard, mergeBoards, refreshBoards, withChanges, withoutDeleted } from "@/boards/history.js";
import { findPanel, insertBeside, newId, panel, panels, remove, replacePanel, sanitize, split, swap } from "@/layout/model.js";
import { cleanSshHost } from "@/remote/remote.js";

export const WORKSPACE_VERSION = 1;
export const MAX_CLOSED_TABS = 10;
export const MAX_MRU = 20;
export const MAX_TAB_TITLE = 80;
export const MAX_SPACE_GIT_REPOS = 64;
export const LEFT_VIEWS = ["explorer", "search", "skills", "boards"];
export const ACTIVITY_FILTERS = ["all", "messages", "memory", "tasks"];
export const DEFAULT_SPACE_UI = Object.freeze({
  mode: "normal",
  filesOpen: true,
  leftView: "explorer",
  gitOpen: false,
  gitFollow: "space",
  sideOpen: true,
  sideWidth: 0.35,
  activityFilter: "all",
});
export const MIN_SIDE_WIDTH = 0.15;
export const MAX_SIDE_WIDTH = 0.6;
/** Which repository Changes shows: the Space's (chosen in its repo menu) or the one of the focused terminal's folder. */
export const GIT_FOLLOW = ["space", "terminal"];

const clampSideWidth = (width) => Math.min(MAX_SIDE_WIDTH, Math.max(MIN_SIDE_WIDTH, width));

function cleanSpaceUi(raw) {
  if (!raw || typeof raw !== "object") return null;
  const out = {};
  if (raw.mode === "editor" || raw.mode === "normal") out.mode = raw.mode;
  if (typeof raw.filesOpen === "boolean") out.filesOpen = raw.filesOpen;
  if (LEFT_VIEWS.includes(raw.leftView)) out.leftView = raw.leftView;
  if (typeof raw.gitOpen === "boolean") out.gitOpen = raw.gitOpen;
  if (GIT_FOLLOW.includes(raw.gitFollow)) out.gitFollow = raw.gitFollow;
  if (typeof raw.sideOpen === "boolean") out.sideOpen = raw.sideOpen;
  if (typeof raw.sideWidth === "number" && Number.isFinite(raw.sideWidth)) out.sideWidth = clampSideWidth(raw.sideWidth);
  if (ACTIVITY_FILTERS.includes(raw.activityFilter)) out.activityFilter = raw.activityFilter;
  return Object.keys(out).length ? out : null;
}

/** Resolves a space's UI toggles (Files, Editor mode, Changes, side bar), falling back to global ui then defaults. */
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
    leftView: LEFT_VIEWS.includes(space?.ui?.leftView)
      ? space.ui.leftView
      : (LEFT_VIEWS.includes(fb.left?.view) ? fb.left.view : DEFAULT_SPACE_UI.leftView),
    gitOpen: typeof space?.ui?.gitOpen === "boolean"
      ? space.ui.gitOpen
      : (typeof fb.right?.open === "boolean" ? fb.right.open : DEFAULT_SPACE_UI.gitOpen),
    gitFollow: GIT_FOLLOW.includes(space?.ui?.gitFollow) ? space.ui.gitFollow : DEFAULT_SPACE_UI.gitFollow,
    sideOpen: typeof space?.ui?.sideOpen === "boolean" ? space.ui.sideOpen : DEFAULT_SPACE_UI.sideOpen,
    sideWidth: cleanSpaceUi(space?.ui)?.sideWidth ?? DEFAULT_SPACE_UI.sideWidth,
    activityFilter: ACTIVITY_FILTERS.includes(space?.ui?.activityFilter) ? space.ui.activityFilter : DEFAULT_SPACE_UI.activityFilter,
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
/** The side bar of a Space: one tab of its `tabs`, so what walks the tabs also finds its panels (D74). */
export const pinnedTab = (space) => space?.tabs.find((t) => t.pinned) ?? null;
/** The tabs of a Space that the tab bar shows. */
export const barTabs = (space) => (space?.tabs ?? []).filter((t) => !t.pinned);
export const activeTab = (ws) => {
  const space = activeSpace(ws);
  const tabs = barTabs(space);
  return tabs.find((t) => t.id === space.activeTab) ?? tabs[0];
};

/** The tab with the keyboard: the side bar while it is open and focused, otherwise the active one. */
export const currentTab = (ws) => {
  const space = activeSpace(ws);
  const bar = space.isSideFocused && spaceUi(space).sideOpen ? pinnedTab(space) : null;
  return bar ?? activeTab(ws);
};

/**
 * Whether a tab is on the screen: the active one, or the side bar while it is open. The compact view
 * shows only one: the bar is a drawer over the tab, open while it has the keyboard.
 */
export function isTabShown(ws, tabId, isCompact = false) {
  const space = activeSpace(ws);
  if (isCompact) return currentTab(ws).id === tabId;
  const bar = spaceUi(space).sideOpen ? pinnedTab(space) : null;
  return Boolean(tabId) && (activeTab(ws).id === tabId || bar?.id === tabId);
}

const panelTab = (space, panelId) => space.tabs.find((t) => findPanel(t.tree, panelId)) ?? null;

function withoutPin({ pinned: _, ...tab }) {
  return tab;
}

function withSideFocus({ isSideFocused: _, ...space }, isFocused) {
  return isFocused ? { ...space, isSideFocused: true } : space;
}

/**
 * What every Space keeps after its tabs change: one side bar at most, one normal tab at least, and an
 * active tab and `mru` that exist. With only a bar left, `isBarKept` adds a terminal beside it;
 * otherwise the bar becomes a normal tab.
 */
function settleSpace(space, { isBarKept = true } = {}) {
  const bar = pinnedTab(space);
  let tabs = space.tabs.map((t) => (t.pinned && t !== bar ? withoutPin(t) : t));
  if (tabs.every((t) => t.pinned)) tabs = bar && !isBarKept ? [withoutPin(bar)] : [...tabs, newTab(space.cwd)];
  const normal = new Set(barTabs({ tabs }).map((t) => t.id));
  const mru = space.mru.filter((id) => normal.has(id));
  const activeTab = normal.has(space.activeTab) ? space.activeTab : (mru[0] ?? [...normal][0]);
  return withSideFocus({ ...space, tabs, activeTab, mru }, space.isSideFocused && tabs.some((t) => t.pinned));
}

function mapSpace(ws, spaceId, fn) {
  return { ...ws, spaces: ws.spaces.map((s) => (s.id === spaceId ? fn(s) : s)) };
}

function mapCurrentTab(ws, fn) {
  const space = activeSpace(ws);
  const tabId = currentTab(ws).id;
  return mapSpace(ws, space.id, (s) => ({ ...s, tabs: s.tabs.map((t) => (t.id === tabId ? fn(t) : t)) }));
}

function touchMru(mru, tabId) {
  return [tabId, ...mru.filter((id) => id !== tabId)].slice(0, MAX_MRU);
}

export function updateTab(ws, fn) {
  return mapCurrentTab(ws, fn);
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
  const isBar = pinnedTab(space)?.id === tabId;
  const selected = mapSpace(ws, space.id, (s) =>
    withSideFocus(isBar ? { ...s, ui: { ...s.ui, sideOpen: true } } : { ...s, activeTab: tabId, mru: touchMru(s.mru, tabId) }, isBar));
  return selectSpace(selected, space.id);
}

/** Goes to a panel wherever it is, in any Space: its tab is selected, or the side bar opens. */
export function focusPanel(ws, tabId, panelId = null) {
  return updateTabById(selectTab(ws, tabId), tabId, (t) => ({ ...t, focus: findPanel(t.tree, panelId) ? panelId : t.focus, zoom: false }));
}

export function addTab(ws, tab) {
  const space = activeSpace(ws);
  const normal = withoutPin(tab);
  const index = space.tabs.findIndex((t) => t.id === space.activeTab);
  const withTab = mapSpace(ws, space.id, (s) => {
    const tabs = [...s.tabs];
    tabs.splice(index + 1, 0, normal);
    return { ...s, tabs };
  });
  return selectTab(withTab, normal.id);
}

/** Moves a normal tab to its final position within its space; active tab, mru and panel state stay. */
export function moveTab(ws, tabId, toIndex) {
  const space = ws.spaces.find((s) => barTabs(s).some((t) => t.id === tabId));
  if (!space) return ws;
  const tabs = barTabs(space);
  const from = tabs.findIndex((t) => t.id === tabId);
  const to = Math.max(0, Math.min(toIndex, tabs.length - 1));
  if (from === to) return ws;
  const [tab] = tabs.splice(from, 1);
  tabs.splice(to, 0, tab);
  return mapSpace(ws, space.id, (s) => ({ ...s, tabs: [...tabs, ...s.tabs.filter((t) => t.pinned)] }));
}

/** Closes a tab, remembering its layout (without live sessions) for `reopenTab`. */
export function closeTab(ws, tabId) {
  const space = ws.spaces.find((s) => s.tabs.some((t) => t.id === tabId));
  if (!space) return ws;
  const tab = space.tabs.find((t) => t.id === tabId);
  const closed = [{ spaceId: space.id, host: space.host ?? null, tab: withoutPin(forgetSessions(tab)) }, ...ws.closedTabs].slice(0, MAX_CLOSED_TABS);
  const index = barTabs(space).findIndex((t) => t.id === tabId);
  const next = mapSpace(ws, space.id, (s) => {
    const tabs = s.tabs.filter((t) => t.id !== tabId);
    const mru = s.mru.filter((id) => id !== tabId);
    const neighbor = barTabs({ tabs })[Math.max(0, index - 1)]?.id;
    return settleSpace({ ...s, tabs, mru, activeTab: s.activeTab === tabId ? (mru[0] ?? neighbor) : s.activeTab });
  });
  return { ...next, closedTabs: closed };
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
  const tabs = barTabs(space);
  const order = space.mru.filter((id) => tabs.some((t) => t.id === id));
  for (const t of tabs) if (!order.includes(t.id)) order.push(t.id);
  if (order.length < 2) return ws;
  const pos = order.indexOf(space.activeTab);
  const next = order[(pos + step + order.length) % order.length];
  return mapSpace(ws, space.id, (s) => withSideFocus({ ...s, activeTab: next }, false));
}

export function gotoTab(ws, n) {
  const tabs = barTabs(activeSpace(ws));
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

/** Inserts `newPanel` next to the focused panel of the current tab and focuses it. */
export function splitFocused(ws, newPanel, dir) {
  return mapCurrentTab(ws, (t) => ({ ...t, tree: split(t.tree, t.focus, newPanel, dir), focus: newPanel.id, zoom: false }));
}

/** A tab with another tree, without the boxes of the panels that left. */
function withTree(tab, tree) {
  const floats = Object.fromEntries(Object.entries(tab.floats ?? {}).filter(([id]) => findPanel(tree, id)));
  // A tab with only floating panels left has nothing to float over: dock them all back.
  const isAllFloating = panels(tree).every((p) => floats[p.id]);
  return { ...tab, tree, focus: findPanel(tree, tab.focus) ? tab.focus : panels(tree)[0].id, zoom: false, floats: isAllFloating ? {} : floats };
}

/**
 * Removes a panel from its tab in the active Space. Returns `{ ws, tabClosed }`; closing the last
 * panel closes the tab, or takes the side bar away.
 */
export function closePanel(ws, panelId) {
  const tab = panelTab(activeSpace(ws), panelId);
  if (!tab) return { ws, tabClosed: false };
  const tree = remove(tab.tree, panelId);
  if (!tree) return { ws: closeTab(ws, tab.id), tabClosed: !tab.pinned };
  return { ws: updateTabById(ws, tab.id, (t) => withTree(t, tree)), tabClosed: false };
}

/** The tabs without the panels of those boards, and without the tabs that only had them. */
function withoutBoards(tabs, ids) {
  const isGone = (panel) => panel.kind === "board" && ids.includes(panel.state?.id);
  return tabs.flatMap((tab) => {
    const gone = panels(tab.tree).filter(isGone);
    if (!gone.length) return [tab];
    const tree = gone.reduce((rest, panel) => rest && remove(rest, panel.id), tab.tree);
    return tree ? [withTree(tab, tree)] : [];
  });
}

/** Deletes a board of an agent in every Space of this machine that has it: its terminal may have moved. */
export function deleteBoard(ws, id) {
  const isIt = (panel) => panel.kind === "board" && panel.state?.id === id;
  const isOpen = (space) => space.tabs.some((tab) => panels(tab.tree).some(isIt));
  const has = (space) => !space.host && (isOpen(space) || (space.boards ?? []).some((board) => board.id === id));
  const ids = new Set(ws.spaces.filter(has).map((space) => space.id));
  let next = { ...ws, spaces: ws.spaces.map((space) => (ids.has(space.id) ? dropBoard(space, id) : space)) };
  for (const tab of next.spaces.filter((space) => ids.has(space.id)).flatMap((space) => space.tabs)) {
    const shown = panels(tab.tree).filter(isIt);
    if (!shown.length) continue;
    const tree = shown.reduce((rest, panel) => rest && remove(rest, panel.id), tab.tree);
    next = tree ? updateTabById(next, tab.id, (one) => withTree(one, tree)) : closeTab(next, tab.id);
  }
  // It could not be shown if its tab was opened again. The list of before: closing its own tab took a place in it.
  return { ...next, closedTabs: ws.closedTabs.flatMap((closed) => withoutBoards([closed.tab], [id]).map((tab) => ({ ...closed, tab }))) };
}

/** Where `movePanel` takes a panel: its Space and its tab, with no tab when a new one is needed. */
function destinationOf(ws, target) {
  const own = activeSpace(ws);
  if (target.kind === "pinned") return { space: own, tab: pinnedTab(own) };
  if (target.kind === "panel") {
    const tab = panelTab(own, target.panelId);
    return tab && { space: own, tab };
  }
  if (target.kind === "tab") {
    const space = ws.spaces.find((s) => s.tabs.some((t) => t.id === target.tabId));
    return space && { space, tab: space.tabs.find((t) => t.id === target.tabId) };
  }
  const space = ws.spaces.find((s) => s.id === target.spaceId);
  return space && { space, tab: target.kind === "space" ? space.tabs.find((t) => t.id === space.activeTab) : null };
}

/**
 * Moves a panel of the active Space. `target` is one of:
 * { kind: "panel", panelId, side } (side: left/right/top/bottom, or "center" to swap),
 * { kind: "pinned" } (the side bar), { kind: "tab", tabId } (any space), { kind: "newTab", spaceId }
 * or { kind: "space", spaceId } (that space's active tab). A tab left empty disappears; a space left
 * without tabs gets a new terminal tab. Panels keep their id and state, so a terminal keeps its session.
 */
export function movePanel(ws, panelId, target) {
  const own = activeSpace(ws);
  const source = panelTab(own, panelId);
  const dest = source && destinationOf(ws, target);
  if (!dest || (own.host ?? null) !== (dest.space.host ?? null)) return ws;
  const isSameTab = dest.tab?.id === source.id;
  if (target.kind === "panel" ? target.panelId === panelId : isSameTab) return ws;
  const moving = findPanel(source.tree, panelId);

  if (target.side === "center") {
    const other = findPanel(dest.tab.tree, target.panelId);
    const swapped = isSameTab
      ? updateTabById(ws, source.id, (t) => ({ ...t, tree: swap(t.tree, panelId, other.id) }))
      : updateTabById(updateTabById(ws, source.id, (t) => withTree(t, replacePanel(t.tree, panelId, other))), dest.tab.id, (t) => withTree(t, replacePanel(t.tree, other.id, moving)));
    return focusPanel(swapped, dest.tab.id, panelId);
  }

  const insert = (tree, beside) => (target.kind === "panel" ? insertBeside(tree, target.panelId, moving, target.side) : split(tree, beside, moving, "row"));
  const rest = remove(source.tree, panelId);
  const created = dest.tab ? null : { ...newTab(dest.space.cwd), tree: moving, focus: panelId, ...(target.kind === "pinned" ? { pinned: true } : {}) };
  const moved = ws.spaces.map((s) => {
    if (s.id !== own.id && s.id !== dest.space.id) return s;
    const tabs = s.tabs
      .map((t) => (t.id !== source.id ? t : rest && withTree(t, rest)))
      .filter(Boolean)
      .map((t) => (t.id === dest.tab?.id ? { ...t, tree: insert(t.tree, t.focus) } : t));
    return settleSpace({ ...s, tabs: created && s.id === dest.space.id ? [...tabs, created] : tabs });
  });
  return focusPanel({ ...ws, spaces: moved }, (dest.tab ?? created).id, panelId);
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
      return {
        id: String(t.id ?? newId("t")),
        title: cleanTabTitle(t.title),
        tree,
        focus,
        zoom: Boolean(t.zoom),
        ...(t.pinned === true ? { pinned: true } : {}),
      };
    })
    .filter(Boolean);
  if (!tabs.length) return null;
  const explorer = (Array.isArray(s.explorer) ? s.explorer : []).filter((p) => typeof p === "string").slice(0, 256);
  const host = cleanSshHost(s.host);
  const deletedBoards = host ? [] : cleanDeleted(s.deletedBoards);
  const boards = host ? [] : withoutDeleted(cleanBoards(s.boards), deletedBoards);
  const gitRepos = cleanGitRepos(s.gitRepos);
  const activeGitRepo = cleanRepoPath(s.activeGitRepo);
  const ui = cleanSpaceUi(s.ui);
  return settleSpace({
    id: String(s.id ?? newId("w")),
    name: String(s.name ?? "space"),
    cwd: typeof s.cwd === "string" && s.cwd ? s.cwd : home,
    ...(host ? { host } : {}),
    ...(typeof s.icon === "string" && s.icon ? { icon: s.icon } : {}),
    ...(s.archived === true ? { archived: true } : {}),
    ...(boards.length ? { boards } : {}), ...(deletedBoards.length ? { deletedBoards } : {}),
    ...(gitRepos.length ? { gitRepos } : {}),
    ...(activeGitRepo ? { activeGitRepo } : {}),
    ...(ui ? { ui } : {}),
    tabs,
    activeTab: s.activeTab,
    mru: Array.isArray(s.mru) ? s.mru : [],
    explorer,
  }, { isBarKept: false });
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
 * a new panel inside an existing tab in an extra tab titled `rescuedTitle`, or in the side bar of the
 * host if it was pinned. A panel the other device closed is
 * dropped unless it has unsaved changes here. Active tab and view toggles stay this client's.
 */
export function mergeSpace(local, remote, base = null, keep = new Set(), rescuedTitle = null) {
  const remoteTabIds = new Set(remote.tabs.map((t) => t.id));
  const remotePanelIds = new Set(remote.tabs.flatMap((t) => panels(t.tree).map((p) => p.id)));
  const baseTabIds = new Set((base?.tabs ?? []).map((t) => t.id));
  const basePanelIds = new Set((base?.tabs ?? []).flatMap((t) => panels(t.tree).map((p) => p.id)));
  const isOurs = (p) => !remotePanelIds.has(p.id) && (!basePanelIds.has(p.id) || keep.has(p.id));

  const remoteBar = pinnedTab(remote);
  const addedTabs = [];
  const joined = [];
  const rescued = [];
  for (const tab of local.tabs) {
    const inBar = tab.pinned && remoteBar ? joined : rescued;
    if (remoteTabIds.has(tab.id)) {
      inBar.push(...panels(tab.tree).filter(isOurs));
      continue;
    }
    if (!baseTabIds.has(tab.id)) {
      const tree = panels(tab.tree).filter((p) => remotePanelIds.has(p.id)).reduce((t, p) => (t ? remove(t, p.id) : t), tab.tree);
      if (!tree) continue;
      if (tab.pinned && remoteBar) {
        joined.push(...panels(tree));
        continue;
      }
      addedTabs.push({ ...tab, tree, focus: findPanel(tree, tab.focus) ? tab.focus : panels(tree)[0].id });
      continue;
    }
    inBar.push(...panels(tab.tree).filter(isOurs));
  }

  // Two devices pinned panels at once: the bar of the host stays, and the panels of this one join it.
  const joinBar = (tab) => joined.reduce((t, p) => ({ ...t, tree: split(t.tree, panels(t.tree).at(-1).id, p, "row") }), tab);

  // Floating panels are this client's view: kept for tabs both sides have, if the panel still is.
  const localFloats = new Map(local.tabs.map((t) => [t.id, t.floats]));
  const withFloats = (tab) => {
    const floats = Object.fromEntries(Object.entries(localFloats.get(tab.id) ?? {}).filter(([id]) => findPanel(tab.tree, id)));
    return Object.keys(floats).length && panels(tab.tree).some((p) => !floats[p.id]) ? { ...tab, floats } : tab;
  };
  const joinedTabs = [...remote.tabs.map((t) => withFloats(t === remoteBar ? joinBar(t) : t)), ...addedTabs];
  if (rescued.length) {
    const [first, ...rest] = rescued;
    const tree = rest.reduce((t, p, i) => split(t, rescued[i].id, p, "row"), first);
    joinedTabs.push({ id: newId("t"), title: rescuedTitle, tree, focus: first.id, zoom: false });
  }
  const deletedBoards = local.host ? [] : cleanDeleted([...(local.deletedBoards ?? []), ...(remote.deletedBoards ?? [])]);
  const tabs = withoutBoards(joinedTabs, deletedBoards);
  const hasTab = (id) => barTabs({ tabs }).some((t) => t.id === id);
  const activeTab = hasTab(local.activeTab) ? local.activeTab : remote.activeTab;
  const mru = [...new Set([...(local.mru ?? []), ...(remote.mru ?? [])])].filter(hasTab).slice(0, MAX_MRU);
  // Where the Space runs is this client's: the host's copy never moves it to another machine.
  const { host: _h, boards: _b, deletedBoards: _d, ...shared } = remote;
  // One that is open may not be in the list any more.
  const open = local.host ? [] : withoutDeleted([...boardsOf(local), ...boardsOf(remote)], deletedBoards);
  const boards = local.host ? [] : withChanges(mergeBoards(withoutDeleted(local.boards ?? [], deletedBoards), withoutDeleted(remote.boards ?? [], deletedBoards)), open);
  const merged = { ...shared, id: local.id, ...(local.host ? { host: local.host } : {}), ...(local.ui ? { ui: local.ui } : {}), ...(boards.length ? { boards } : {}), ...(deletedBoards.length ? { deletedBoards } : {}), tabs, activeTab, mru };
  return settleSpace(withSideFocus(refreshBoards(merged, [...boards, ...open]), local.isSideFocused), { isBarKept: false });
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
