import { describe, expect, it } from "vitest";
import { findPanel, panel, panels } from "@/layout/model.js";
import {
  activeSpace, activeTab, addSpace, addTerminalTab, addSpaceGitRepos, addTab, archiveSpace, closePanel, closeTab, cycleMru, cycleSpace, DEFAULT_SPACE_UI, deserialize, emptyWorkspace,
  gotoTab, lastPanelOf, MAX_SPACE_GIT_REPOS, MAX_TAB_TITLE, mergeSpace, movePanel, moveSpace, moveTab, removeSpace, removeSpaceGitRepo, renameTab, newTab, reopenTab, selectSpace, selectTab, serialize, setSpaceActiveGitRepo, spaceUi, splitFocused, stepSpace, terminalPanel, unsavedPanels, updateSpaceUi,
  deleteBoard,
} from "@/layout/workspace.js";

const base = () => emptyWorkspace("/home/u");

describe("tabs", () => {
  it("adds after the active tab and focuses it", () => {
    let ws = base();
    const first = activeTab(ws).id;
    ws = addTab(ws, newTab("/a"));
    ws = selectTab(ws, first);
    const third = newTab("/b");
    ws = addTab(ws, third);
    expect(activeSpace(ws).tabs.map((t) => t.id)[1]).toBe(third.id);
    expect(activeTab(ws).id).toBe(third.id);
  });

  it("closing goes to the most recently used tab and can be reopened without sessions", () => {
    let ws = base();
    const a = activeTab(ws).id;
    ws = addTab(ws, newTab("/b"));
    const b = activeTab(ws).id;
    ws = addTab(ws, newTab("/c"));
    ws = selectTab(ws, a);
    ws = selectTab(ws, activeSpace(ws).tabs[2].id);
    ws = closeTab(ws, activeTab(ws).id);
    expect(activeTab(ws).id).toBe(a);
    ws = reopenTab(ws);
    expect(activeSpace(ws).tabs).toHaveLength(3);
    expect(panels(activeTab(ws).tree)[0].state.sessionId).toBeNull();
    expect(activeSpace(ws).tabs.some((t) => t.id === b)).toBe(true);
  });

  it("closing the last tab leaves a fresh one", () => {
    let ws = base();
    ws = closeTab(ws, activeTab(ws).id);
    expect(activeSpace(ws).tabs).toHaveLength(1);
    expect(ws.closedTabs).toHaveLength(1);
  });

  it("cycles by recent use and jumps by number", () => {
    let ws = base();
    const a = activeTab(ws).id;
    ws = addTab(ws, newTab("/b"));
    const b = activeTab(ws).id;
    ws = addTab(ws, newTab("/c"));
    expect(activeTab(cycleMru(ws, 1)).id).toBe(b);
    expect(activeTab(gotoTab(ws, 1)).id).toBe(a);
    expect(activeTab(gotoTab(ws, 9)).id).toBe(activeSpace(ws).tabs[2].id);
  });

  it("reorders tabs without touching the active tab, mru, ids or panel state", () => {
    let ws = base();
    const a = activeTab(ws).id;
    ws = addTab(ws, newTab("/b"));
    const b = activeTab(ws).id;
    ws = addTab(ws, newTab("/c"));
    const c = activeTab(ws).id;
    ws = selectTab(ws, b);
    const before = activeSpace(ws);

    const moved = moveTab(ws, a, 2);
    expect(activeSpace(moved).tabs.map((t) => t.id)).toEqual([b, c, a]);
    expect(activeSpace(moved).activeTab).toBe(b);
    expect(activeSpace(moved).mru).toEqual(before.mru);
    expect(activeSpace(moved).tabs.find((t) => t.id === a).tree).toBe(before.tabs.find((t) => t.id === a).tree);
    expect(activeSpace(ws).tabs.map((t) => t.id)).toEqual([a, b, c]);
  });

  it("clamps tab reorder indexes and ignores unknown tabs", () => {
    let ws = base();
    const a = activeTab(ws).id;
    ws = addTab(ws, newTab("/b"));
    const b = activeTab(ws).id;
    ws = addTab(ws, newTab("/c"));
    const c = activeTab(ws).id;

    expect(activeSpace(moveTab(ws, b, 0)).tabs.map((t) => t.id)).toEqual([b, a, c]);
    expect(activeSpace(moveTab(ws, a, 99)).tabs.map((t) => t.id)).toEqual([b, c, a]);
    expect(moveTab(ws, a, 0)).toBe(ws);
    expect(moveTab(ws, "missing", 1)).toBe(ws);
  });

  it("renames a tab, sanitizes/caps the title, resets on blank, and preserves it across close/reopen", () => {
    let ws = base();
    const first = activeTab(ws).id;
    ws = addSpace(ws, "other", "/o");
    const otherTab = activeTab(ws).id;

    // Renames a tab in another space without mutating focus or active space.
    const renamed = renameTab(ws, first, "  Backend\n\tAPI  ");
    expect(renamed.spaces[0].tabs[0].title).toBe("Backend API");
    expect(ws.spaces[0].tabs[0].title).toBeNull();
    expect(activeTab(renamed).id).toBe(otherTab);

    // Caps title length and resets to null when blank or null.
    const capped = renameTab(renamed, otherTab, "x".repeat(MAX_TAB_TITLE + 25));
    expect(activeTab(capped).title).toHaveLength(MAX_TAB_TITLE);
    expect(activeTab(renameTab(capped, otherTab, "   ")).title).toBeNull();
    expect(activeTab(renameTab(capped, otherTab, null)).title).toBeNull();

    // Unknown tab id is a no-op.
    expect(renameTab(capped, "missing-tab", "Nope")).toBe(capped);

    // Closing and reopening preserves the custom title.
    const reopened = reopenTab(closeTab(capped, otherTab));
    expect(activeTab(reopened).title).toBe("x".repeat(MAX_TAB_TITLE));
  });
});

describe("panels", () => {
  it("splits, zoom resets, and closing the last panel closes the tab", () => {
    let ws = base();
    ws = { ...ws, spaces: ws.spaces.map((s) => ({ ...s, tabs: s.tabs.map((t) => ({ ...t, zoom: true })) })) };
    const p = terminalPanel("/x");
    ws = splitFocused(ws, p, "row");
    expect(activeTab(ws).focus).toBe(p.id);
    expect(activeTab(ws).zoom).toBe(false);
    let result = closePanel(ws, p.id);
    expect(result.tabClosed).toBe(false);
    result = closePanel(result.ws, activeTab(result.ws).focus);
    expect(result.tabClosed).toBe(true);
  });

  it("forgets a closed floating panel and docks the rest when only floats remain", () => {
    let ws = base();
    const a = terminalPanel("/a");
    const b = terminalPanel("/b");
    ws = splitFocused(splitFocused(ws, a, "row"), b, "row");
    const first = panels(activeTab(ws).tree)[0].id;
    ws = { ...ws, spaces: ws.spaces.map((s) => ({ ...s, tabs: s.tabs.map((t) => ({ ...t, floats: { [a.id]: { x: 0, y: 0, w: 0.5, h: 0.5 }, [b.id]: { x: 0.5, y: 0.5, w: 0.5, h: 0.5 } } })) })) };
    let result = closePanel(ws, b.id);
    expect(Object.keys(activeTab(result.ws).floats)).toEqual([a.id]);
    result = closePanel(result.ws, first);
    expect(activeTab(result.ws).floats).toEqual({});
  });

  it("moves a panel to another tab", () => {
    let ws = base();
    const p = terminalPanel("/x");
    ws = splitFocused(ws, p, "row");
    const source = activeTab(ws).id;
    ws = addTab(ws, newTab("/y"));
    const target = activeTab(ws).id;
    ws = selectTab(ws, source);
    ws = movePanel(ws, p.id, { kind: "tab", tabId: target });
    expect(activeTab(ws).id).toBe(target);
    expect(panels(activeTab(ws).tree).map((x) => x.id)).toContain(p.id);
    expect(panels(activeSpace(ws).tabs.find((t) => t.id === source).tree)).toHaveLength(1);
  });
});

describe("drag and drop", () => {
  it("moves a panel beside another one in the same tab", () => {
    let ws = base();
    const first = activeTab(ws).focus;
    const p = terminalPanel("/x");
    ws = splitFocused(ws, p, "row");
    ws = movePanel(ws, p.id, { kind: "panel", panelId: first, side: "top" });
    const tree = activeTab(ws).tree;
    expect(tree.dir).toBe("column");
    expect(tree.a.id).toBe(p.id);
    expect(tree.b.id).toBe(first);
    ws = movePanel(ws, p.id, { kind: "panel", panelId: first, side: "center" });
    expect(activeTab(ws).tree.a.id).toBe(first);
  });

  it("moves a panel to a tab of another space and keeps its session", () => {
    let ws = base();
    const p = terminalPanel("/x", 42);
    ws = splitFocused(ws, p, "row");
    const sourceSpace = ws.activeSpace;
    ws = addSpace(ws, "other", "/o");
    const otherTab = activeTab(ws).id;
    ws = { ...ws, activeSpace: sourceSpace };
    ws = movePanel(ws, p.id, { kind: "tab", tabId: otherTab });
    expect(activeTab(ws).id).toBe(otherTab);
    expect(findPanel(activeTab(ws).tree, p.id).state.sessionId).toBe(42);
    expect(panels(ws.spaces.find((s) => s.id === sourceSpace).tabs[0].tree)).toHaveLength(1);
  });

  it("opens a new tab for the panel and never leaves a space without tabs", () => {
    let ws = base();
    const only = activeTab(ws).focus;
    const sourceSpace = ws.activeSpace;
    ws = addSpace(ws, "other", "/o");
    const target = ws.activeSpace;
    ws = { ...ws, activeSpace: sourceSpace };
    ws = movePanel(ws, only, { kind: "newTab", spaceId: target });
    expect(ws.activeSpace).toBe(target);
    expect(activeTab(ws).tree.id).toBe(only);
    const left = ws.spaces.find((s) => s.id === sourceSpace);
    expect(left.tabs).toHaveLength(1);
    expect(left.tabs[0].tree.id).not.toBe(only);
  });
});

describe("spaces and persistence", () => {
  it("adds and cycles spaces", () => {
    let ws = addSpace(base(), "work", "/w");
    expect(activeSpace(ws).name).toBe("work");
    expect(activeSpace(cycleSpace(ws, 1)).name).toBe("main");
  });

  it("removes spaces, activating the previous one and never leaving zero", () => {
    let ws = addSpace(base(), "work", "/w");
    const work = activeSpace(ws).id;
    ws = closeTab(ws, activeTab(ws).id);
    ws = removeSpace(ws, work, "/h");
    expect(ws.spaces.map((s) => s.name)).toEqual(["main"]);
    expect(activeSpace(ws).name).toBe("main");
    expect(ws.closedTabs).toEqual([]);
    const last = removeSpace(ws, activeSpace(ws).id, "/h");
    expect(last.spaces).toHaveLength(1);
    expect(activeSpace(last).cwd).toBe("/h");
  });

  it("reorders spaces", () => {
    let ws = addSpace(addSpace(base(), "a", "/a"), "b", "/b");
    const b = activeSpace(ws).id;
    expect(moveSpace(ws, b, 0).spaces.map((s) => s.name)).toEqual(["b", "main", "a"]);
  });

  it("round-trips and survives corrupt input", () => {
    const ws = splitFocused(base(), terminalPanel("/x"), "column");
    expect(deserialize(serialize(ws), "/h")).toEqual(ws);
    expect(activeSpace(deserialize("{nope", "/h")).cwd).toBe("/h");
    const broken = JSON.parse(serialize(ws));
    broken.spaces[0].tabs[0].tree.b = { type: "weird" };
    broken.spaces[0].tabs[0].focus = "missing";
    broken.spaces[0].tabs[0].title = 12345;
    const fixed = deserialize(JSON.stringify(broken), "/h");
    expect(activeTab(fixed).tree.type).toBe("panel");
    expect(activeTab(fixed).focus).toBe(activeTab(fixed).tree.id);
    expect(activeTab(fixed).title).toBeNull();

    const titled = renameTab(ws, activeTab(ws).id, "  Docs  ");
    expect(activeTab(deserialize(serialize(titled), "/h")).title).toBe("Docs");
  });

  it("blocks moving panels across spaces with different SSH hosts, but allows same host", () => {
    let ws = base();
    const localPanel = terminalPanel("/x", 10);
    ws = splitFocused(ws, localPanel, "row");
    const localSpaceId = ws.activeSpace;

    ws = addSpace(ws, "prod-a", "/srv/a", "prod");
    const prodASpaceId = ws.activeSpace;
    const prodATabId = activeTab(ws).id;
    const remotePanel = terminalPanel("/srv/a", 77);
    ws = splitFocused(ws, remotePanel, "row");

    ws = addSpace(ws, "prod-b", "/srv/b", "prod");
    const prodBSpaceId = ws.activeSpace;
    const prodBTabId = activeTab(ws).id;

    // Cross-host local -> prod is rejected.
    ws = { ...ws, activeSpace: localSpaceId };
    const blocked = movePanel(ws, localPanel.id, { kind: "tab", tabId: prodATabId });
    expect(blocked).toBe(ws);

    // Same-host prod-a -> prod-b succeeds and keeps sessionId.
    ws = { ...ws, activeSpace: prodASpaceId };
    const moved = movePanel(ws, remotePanel.id, { kind: "tab", tabId: prodBTabId });
    expect(moved.activeSpace).toBe(prodBSpaceId);
    expect(findPanel(activeTab(moved).tree, remotePanel.id).state.sessionId).toBe(77);
  });

  it("keeps closed remote tabs from reopening into a local space and sanitizes host on deserialize", () => {
    let ws = addSpace(base(), "prod", "/srv", "prod");
    const prodSpaceId = ws.activeSpace;
    ws = closeTab(ws, activeTab(ws).id);
    // Simulate deleting the remote space manually while leaving its closedTab behind.
    const localOnly = { ...ws, spaces: ws.spaces.filter((s) => s.id !== prodSpaceId), activeSpace: ws.spaces[0].id };
    const after = reopenTab(localOnly);
    expect(after.spaces[0].tabs).toHaveLength(1);

    const saved = JSON.parse(serialize(addSpace(base(), "prod", "/srv", "prod")));
    saved.spaces[1].host = "-oProxyCommand=sh";
    const parsed = deserialize(JSON.stringify(saved), "/h");
    expect(parsed.spaces[1].host).toBeUndefined();
  });
});

describe("archived spaces", () => {
  const three = () => addSpace(addSpace(base(), "b", "/b"), "c", "/c");
  const names = (ws) => ws.spaces.map((s) => s.name);

  it("archiving hides a space, keeps its tabs and moves focus to the nearest shown one", () => {
    let ws = three();
    const [a, b, c] = ws.spaces;
    ws = archiveSpace(ws, c.id, "/h");
    expect(ws.spaces.find((s) => s.id === c.id)).toMatchObject({ archived: true, tabs: c.tabs });
    expect(ws.activeSpace).toBe(b.id);
    ws = archiveSpace(selectSpace(ws, a.id), b.id, "/h");
    expect(ws.activeSpace).toBe(a.id);
  });

  it("archiving the last shown space opens a fresh one instead of an empty sidebar", () => {
    const ws = archiveSpace(base(), base().spaces[0].id, "/h");
    const shown = ws.spaces.filter((s) => !s.archived);
    expect(shown).toHaveLength(1);
    expect(ws.activeSpace).toBe(shown[0].id);
  });

  it("selecting an archived space brings it back", () => {
    let ws = three();
    const b = ws.spaces[1].id;
    ws = selectSpace(archiveSpace(ws, b, "/h"), b);
    expect(ws.activeSpace).toBe(b);
    expect(ws.spaces[1].archived).toBeUndefined();
    expect(selectSpace(ws, "missing")).toBe(ws);
    const c = ws.spaces[2];
    const viaTab = selectTab(archiveSpace(ws, c.id, "/h"), c.tabs[0].id);
    expect(viaTab.activeSpace).toBe(c.id);
    expect(viaTab.spaces[2].archived).toBeUndefined();
  });

  it("cycling skips archived spaces", () => {
    let ws = three();
    const [a, b, c] = ws.spaces;
    ws = archiveSpace(selectSpace(ws, a.id), b.id, "/h");
    expect(cycleSpace(ws, 1).activeSpace).toBe(c.id);
    expect(cycleSpace(cycleSpace(ws, 1), 1).activeSpace).toBe(a.id);
  });

  it("steps a space past archived neighbors and stops at the ends", () => {
    let ws = three();
    const [a, b, c] = ws.spaces;
    ws = archiveSpace(ws, b.id, "/h");
    expect(names(stepSpace(ws, a.id, 1))).toEqual(["c", "b", "main"]);
    expect(stepSpace(ws, a.id, -1)).toBe(ws);
    expect(stepSpace(ws, c.id, 1)).toBe(ws);
    expect(stepSpace(ws, "missing", 1)).toBe(ws);
  });

  it("survives a save and restore", () => {
    const start = three();
    const ws = archiveSpace(start, start.spaces[0].id, "/h");
    const archivedId = ws.spaces.find((s) => s.archived).id;
    const parsed = deserialize(serialize(ws), "/h");
    expect(parsed.spaces.find((s) => s.id === archivedId).archived).toBe(true);
    expect(parsed.spaces.filter((s) => s.archived)).toHaveLength(1);
  });
});

describe("unsaved panels", () => {
  it("counts only open panels whose dirty flag is still set", () => {
    const a = terminalPanel("/a");
    const b = terminalPanel("/b");
    const ws = splitFocused(splitFocused(base(), a, "row"), b, "row");
    expect(unsavedPanels(ws, { [a.id]: false, gone: true })).toEqual([]);
    expect(unsavedPanels(ws, { [a.id]: false, [b.id]: true }).map((u) => u.panel.id)).toEqual([b.id]);
  });
});

describe("space git repos", () => {
  it("adds, deduplicates, selects, removes and sanitizes space git repos", () => {
    let ws = base();
    const id = ws.activeSpace;
    ws = addSpaceGitRepos(ws, id, ["/ws/a/", "/ws/b", "/ws/a", ""]);
    expect(activeSpace(ws).gitRepos).toEqual(["/ws/a", "/ws/b"]);
    expect(activeSpace(ws).activeGitRepo).toBe("/ws/a");

    ws = setSpaceActiveGitRepo(ws, id, "/ws/b/");
    expect(activeSpace(ws).activeGitRepo).toBe("/ws/b");

    const restored = deserialize(serialize(ws), "/home/u");
    expect(activeSpace(restored).gitRepos).toEqual(["/ws/a", "/ws/b"]);
    expect(activeSpace(restored).activeGitRepo).toBe("/ws/b");

    ws = removeSpaceGitRepo(ws, id, "/ws/b");
    expect(activeSpace(ws).gitRepos).toEqual(["/ws/a"]);
    expect(activeSpace(ws).activeGitRepo).toBe("/ws/a");

    ws = removeSpaceGitRepo(ws, id, "/ws/a");
    expect(activeSpace(ws).gitRepos).toBeUndefined();
    expect(activeSpace(ws).activeGitRepo).toBeUndefined();

    const many = Array.from({ length: MAX_SPACE_GIT_REPOS + 10 }, (_, i) => `/r/${i}`);
    const fresh = base();
    const capped = addSpaceGitRepos(fresh, fresh.activeSpace, many);
    expect(activeSpace(capped).gitRepos).toHaveLength(MAX_SPACE_GIT_REPOS);
  });
});

describe("per-space UI state", () => {
  const SIDE = { activityFilter: "all", sideOpen: true, sideWidth: 0.35 };

  it("isolates Files, Editor mode and Git Changes per space and survives serialize/deserialize", () => {
    let ws = addSpace(base(), "other", "/other");
    const [first, second] = ws.spaces;
    expect(spaceUi(first)).toEqual(DEFAULT_SPACE_UI);
    expect(spaceUi(second)).toEqual(DEFAULT_SPACE_UI);

    ws = updateSpaceUi(ws, first.id, { mode: "editor", filesOpen: false, gitOpen: true, leftView: "search" });
    expect(spaceUi(ws.spaces[0])).toEqual({ mode: "editor", filesOpen: false, leftView: "search", gitOpen: true, gitFollow: "space", ...SIDE });
    expect(spaceUi(ws.spaces[1])).toEqual(DEFAULT_SPACE_UI);

    // No-op update returns the same workspace reference; invalid patch fields are ignored.
    expect(updateSpaceUi(ws, first.id, { mode: "editor" })).toBe(ws);
    expect(updateSpaceUi(ws, first.id, { mode: "invalid" })).toBe(ws);
    expect(spaceUi(updateSpaceUi(ws, first.id, { mode: "invalid", gitOpen: false }).spaces[0])).toEqual({
      mode: "editor",
      filesOpen: false,
      leftView: "search",
      gitOpen: false,
      gitFollow: "space",
      ...SIDE,
    });

    const restored = deserialize(serialize(ws), "/home/u");
    expect(spaceUi(restored.spaces[0])).toEqual({ mode: "editor", filesOpen: false, leftView: "search", gitOpen: true, gitFollow: "space", ...SIDE });
    expect(spaceUi(restored.spaces[1])).toEqual(DEFAULT_SPACE_UI);
  });

  it("falls back to legacy global ui for spaces saved before per-space UI existed and sanitizes invalid values", () => {
    const raw = JSON.parse(serialize(base()));
    delete raw.spaces[0].ui;
    const legacy = deserialize(JSON.stringify(raw), "/home/u");
    expect(legacy.spaces[0].ui).toBeUndefined();
    expect(spaceUi(legacy.spaces[0], { mode: "editor", left: { open: false, view: "search" }, right: { open: true } })).toEqual({
      mode: "editor",
      filesOpen: false,
      leftView: "search",
      gitOpen: true,
      gitFollow: "space",
      ...SIDE,
    });

    raw.spaces[0].ui = { mode: "bogus", filesOpen: "yes", leftView: "agents", gitOpen: true, gitFollow: "elsewhere" };
    const sanitized = deserialize(JSON.stringify(raw), "/home/u");
    expect(sanitized.spaces[0].ui).toEqual({ gitOpen: true });
  });

  it("keeps leftView skills through spaceUi and a save, and falls back to explorer for unknown values", () => {
    let ws = addSpace(base(), "other", "/other");
    const [first, second] = ws.spaces;
    ws = updateSpaceUi(ws, first.id, { leftView: "skills" });
    expect(spaceUi(ws.spaces[0]).leftView).toBe("skills");
    expect(spaceUi(ws.spaces[1]).leftView).toBe("explorer");
    const restored = deserialize(serialize(ws), "/home/u");
    expect(spaceUi(restored.spaces[0]).leftView).toBe("skills");
    expect(spaceUi(restored.spaces[1]).leftView).toBe("explorer");

    const raw = JSON.parse(serialize(base()));
    raw.spaces[0].ui = { leftView: "unknown" };
    expect(spaceUi(deserialize(JSON.stringify(raw), "/home/u").spaces[0]).leftView).toBe("explorer");
  });

  it("keeps the activity filter per space through a save and falls back to all for unknown values", () => {
    let ws = addSpace(base(), "other", "/other");
    const [first, second] = ws.spaces;
    ws = updateSpaceUi(ws, first.id, { activityFilter: "messages" });
    expect(spaceUi(ws.spaces[0]).activityFilter).toBe("messages");
    expect(spaceUi(ws.spaces[1]).activityFilter).toBe("all");

    const restored = deserialize(serialize(ws), "/home/u");
    expect(spaceUi(restored.spaces[0]).activityFilter).toBe("messages");
    expect(spaceUi(restored.spaces[1]).activityFilter).toBe("all");

    const raw = JSON.parse(serialize(base()));
    raw.spaces[0].ui = { activityFilter: "unknown" };
    expect(spaceUi(deserialize(JSON.stringify(raw), "/home/u").spaces[0]).activityFilter).toBe("all");
  });

  it("keeps whether Changes follows the focused terminal per space, through a save", () => {
    let ws = addSpace(base(), "other", "/other");
    const [first] = ws.spaces;
    ws = updateSpaceUi(ws, first.id, { gitFollow: "terminal" });
    expect(spaceUi(ws.spaces[0]).gitFollow).toBe("terminal");
    expect(spaceUi(ws.spaces[1]).gitFollow).toBe("space");
    expect(updateSpaceUi(ws, first.id, { gitFollow: "terminal" })).toBe(ws);
    expect(spaceUi(deserialize(serialize(ws), "/home/u").spaces[0]).gitFollow).toBe("terminal");
  });
});

describe("boards", () => {
  const T = 1767225600000;
  const board = (ms, n = 1, more = {}) => ({
    id: `${ms}-00000000-${n}`,
    title: `Board ${n}`,
    agent: "claude",
    terminal: 7,
    started: 9,
    text: `/s/b${n}.md`,
    html: `/s/b${n}.html`,
    ...more,
  });
  const withBoards = (ws, boards, spaceId = ws.spaces[0].id) => ({
    ...ws,
    spaces: ws.spaces.map((s) => (s.id === spaceId ? { ...s, boards } : s)),
  });

  it("keeps the boards of a local Space through a save", () => {
    const boards = [board(T + 2000, 2), board(T + 1000, 1)];
    const ws = withBoards(base(), boards);
    const restored = deserialize(serialize(ws), "/home/u");
    expect(restored.spaces[0].boards).toEqual(boards);
  });

  it("keeps boards of a local Space but leaves out those of a Space on another machine", () => {
    const remote = addSpace(base(), "prod", "/srv", "prod");
    const localBoards = [board(T + 1000, 1)];
    const ws = withBoards(withBoards(remote, localBoards, remote.spaces[0].id), [board(T + 2000, 2)], remote.spaces[1].id);
    const restored = deserialize(serialize(ws), "/home/u");
    expect(restored.spaces[0].boards).toEqual(localBoards);
    const space = restored.spaces.find((s) => s.id === remote.spaces[1].id);
    expect(space.boards).toBeUndefined();
  });

  it("keeps the change of an open board that is not in the list when another window saved the older one", () => {
    const old = board(T + 1000, 1);
    const openIn = (state) => ({ ...base().spaces[0], tabs: [{ id: "tb", title: "B", tree: { type: "panel", id: "pb", kind: "board", state }, focus: "pb", zoom: false }] });
    const merged = mergeSpace(openIn({ ...old, title: "New", updated: T + 5000 }), openIn(old));
    expect(merged.tabs[0].tree.state).toMatchObject({ title: "New", updated: T + 5000 });
    const listed = mergeSpace(openIn({ ...old, title: "New", updated: T + 5000 }), { ...openIn(old), boards: [old] });
    expect(listed.boards).toMatchObject([{ id: old.id, title: "New", agent: old.agent }]);
  });

  it("drops invalid boards and keeps 30, with a title that is not text set to empty", () => {
    const many = Array.from({ length: 40 }, (_, i) => board(T + (39 - i) * 1000, 39 - i));
    many[0] = { ...many[0], title: 42 };
    many[1] = { ...many[1], title: null };
    const { id: _id, ...withoutId } = many[2];
    many[2] = withoutId;
    many[3] = { ...many[3], text: 7 };
    many[4] = { ...many[4], text: "relative.md" };
    many[5] = { ...many[5], html: 7 };
    many[6] = { ...many[6], html: "relative.html" };
    const ws = withBoards(base(), many);
    const cleaned = deserialize(serialize(ws), "/home/u").spaces[0].boards;
    expect(cleaned).toHaveLength(30);
    expect(cleaned[0]).toMatchObject({ id: many[0].id, title: "" });
    expect(cleaned[1]).toMatchObject({ id: many[1].id, title: "" });
    expect(cleaned.every((b) => typeof b.id === "string" && b.id && typeof b.title === "string")).toBe(true);
    for (const bad of many.slice(2, 7)) {
      if (bad.id) expect(cleaned.some((b) => b.id === bad.id), bad.id).toBe(false);
    }
  });

  it("deletes a board with its panels, and another window does not bring it back", () => {
    const [gone, kept] = [board(T + 2000, 2), board(T + 1000, 1)];
    const original = withBoards(base(), [gone, kept]);
    const space = original.spaces[0];
    const panelOf = (id, state) => ({ type: "panel", id, kind: "board", state });
    const own = { id: "own", title: "B", tree: panelOf("p1", gone), focus: "p1", zoom: false };
    const shared = { id: "shared", title: "S", tree: { type: "split", id: "s", dir: "row", ratio: 0.5, a: panelOf("p2", gone), b: panelOf("p3", kept) }, focus: "p2", zoom: false };
    const before = { ...original, spaces: [{ ...space, tabs: [...space.tabs, own, shared] }] };
    const after = deleteBoard(before, gone.id);
    const left = after.spaces[0];
    expect(left.boards.map((one) => one.id)).toEqual([kept.id]);
    expect(left.tabs.map((tab) => tab.id)).toEqual([...space.tabs.map((tab) => tab.id), "shared"]);
    expect([left.tabs.at(-1).tree.id, left.tabs.at(-1).focus]).toEqual(["p3", "p3"]);
    expect(after.closedTabs).toEqual([]);

    for (const merged of [mergeSpace(before.spaces[0], left), mergeSpace(left, before.spaces[0])]) {
      expect(merged.boards.map((one) => one.id)).toEqual([kept.id]);
      expect(merged.tabs.flatMap((tab) => panels(tab.tree)).filter((panel) => panel.kind === "board").map((panel) => panel.id)).toEqual(["p3"]);
    }
    const older = Array.from({ length: 10 }, (_, i) => ({ spaceId: space.id, tab: { ...space.tabs[0], id: `c${i}` } }));
    const reopened = deleteBoard({ ...before, closedTabs: [{ spaceId: space.id, tab: shared }, ...older.slice(1)] }, gone.id);
    expect(reopened.closedTabs).toHaveLength(10);
    expect(panels(reopened.closedTabs[0].tab.tree).map((panel) => panel.id)).toEqual(["p3"]);
    const onlyIt = { ...space, tabs: [own], activeTab: "own", boards: [gone] };
    expect(mergeSpace({ ...left, tabs: [own], activeTab: "own" }, onlyIt).tabs.length, "never a Space without tabs").toBeGreaterThan(0);
    const saved = deserialize(serialize(after), "/home/u").spaces[0];
    expect(mergeSpace(saved, before.spaces[0]).boards.map((one) => one.id)).toEqual([kept.id]);
    const elsewhere = { ...before, spaces: [{ ...before.spaces[0], host: "prod" }] };
    expect(deleteBoard(elsewhere, gone.id).spaces).toEqual(elsewhere.spaces);
  });

  it("merges the boards of two windows by id, newest first", () => {
    const a = board(T + 3000, 3, { title: "A" });
    const b = board(T + 2000, 2, { title: "B" });
    const c = board(T + 1000, 1, { title: "C" });
    const original = base();
    const local = withBoards(original, [a, b]);
    const remote = withBoards(structuredClone(original), [b, c]);
    const merged = mergeSpace(local.spaces[0], remote.spaces[0]);
    expect(merged.boards.map((x) => x.id)).toEqual([a.id, b.id, c.id]);
    expect(merged.boards.map((x) => x.title)).toEqual(["A", "B", "C"]);
    expect(merged.boards).toHaveLength(3);
  });
});

describe("addTerminalTab", () => {
  it("opens a terminal tab in another space and selects it, keeping the panel state", () => {
    const ws = addSpace(base(), "two", "/b");
    const one = ws.spaces[0];
    const back = selectSpace(ws, one.id);
    const next = addTerminalTab(back, ws.spaces[1].id, { cwd: "/b/x", draft: "claude --resume id" });
    const space = next.spaces[1];
    expect(space.tabs).toHaveLength(2);
    expect(activeSpace(next).id).toBe(space.id);
    expect(activeTab(next).tree.state).toMatchObject({ cwd: "/b/x", draft: "claude --resume id" });
    expect(addTerminalTab(back, "missing", { cwd: "/" })).toBe(back);
  });
});

it("finds the last panel an agent opened, although an older one comes back to the front", () => {
  const tab = (id, terminal = 7) => {
    const tree = panel("board", { id, terminal });
    return { id: `t-${id}`, title: null, tree, focus: tree.id, zoom: false };
  };
  let ws = addTab(base(), tab("002"));
  ws = addTab(gotoTab(ws, 1), tab("001"));
  ws = addTab(ws, tab("003", 8));
  expect(activeSpace(ws).tabs.map((t) => t.id).slice(1)).toEqual(["t-001", "t-003", "t-002"]);
  expect(lastPanelOf(ws, "board", 7).panel.state.id).toBe("002");
  expect(lastPanelOf(addTab(gotoTab(ws, 9), tab("000")), "board", 7).panel.state.id).toBe("002");
  expect(lastPanelOf(ws, "question", 7)).toBeNull();
});
