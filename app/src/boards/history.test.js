import { describe, expect, it } from "vitest";
import { addBoard, boardKey, boardTime, boardsOf, cleanBoards, mergeBoards, neighbours, refreshBoards, showBoard, updateBoard } from "@/boards/history.js";

const BASE = 1767225600000;

const board = (ms, n = 1, more = {}) => ({
  id: `${ms}-00000000-${n}`,
  title: `Board ${n}`,
  agent: "claude",
  terminal: 1,
  started: 9,
  text: `/s/b${n}.md`,
  html: `/s/b${n}.html`,
  ...more,
});

const space = (boards = [], tabs = []) => ({
  id: "s1",
  name: "Work",
  cwd: "/w",
  boards,
  tabs,
  activeTab: tabs[0]?.id,
  mru: tabs.map((t) => t.id),
  explorer: [],
  ui: {},
});

describe("boarding history", () => {
  it("adds a board first in a new space, leaving the old one untouched", () => {
    const older = board(BASE, 1);
    const newer = board(BASE + 1000, 2);
    const before = space([older]);
    const after = addBoard(before, newer);
    expect(after).not.toBe(before);
    expect(after.boards.map((b) => b.id)).toEqual([newer.id, older.id]);
    expect(before.boards).toEqual([older]);
  });

  it("keeps 30 boards and drops the oldest on the 31st", () => {
    let s = space([]);
    for (let n = 1; n <= 31; n += 1) s = addBoard(s, board(BASE + n * 1000, n));
    expect(s.boards).toHaveLength(30);
    expect(s.boards[0].id).toBe(board(BASE + 31_000, 31).id);
    expect(s.boards.some((b) => b.id === board(BASE + 1000, 1).id)).toBe(false);
  });

  it("keeps a board with the same id only once", () => {
    const b = board(BASE, 1);
    const once = addBoard(space([]), b);
    const twice = addBoard(once, { ...b, title: "Again" });
    expect(twice.boards).toHaveLength(1);
    expect(twice.boards[0].id).toBe(b.id);
  });

  it("lists the open board panels that are not in the list, by age", () => {
    const older = board(BASE + 1000, 1);
    const newer = board(BASE + 3000, 3);
    const open = board(BASE + 2000, 2, { agent: undefined });
    const panel = { type: "panel", id: "p-open", kind: "board", state: { id: open.id, terminal: 1, started: 9, title: open.title, text: open.text, html: open.html } };
    const tab = { id: "t1", title: null, tree: panel, focus: panel.id, zoom: false };
    const listed = boardsOf(space([newer, older], [tab]));
    expect(listed.map((b) => b.id)).toEqual([newer.id, open.id, older.id]);
  });

  it("gives the previous and next board of the same terminal and start", () => {
    const b1 = board(BASE + 1000, 1, { terminal: 1, started: 9 });
    const b2 = board(BASE + 2000, 2, { terminal: 2, started: 9 });
    const b3 = board(BASE + 3000, 3, { terminal: 1, started: 9 });
    const b5 = board(BASE + 5000, 5, { terminal: 1, started: 9 });
    const s = space([b5, b3, b2, b1]);
    expect(neighbours(s, b3)).toEqual({ previous: b1, next: b5 });
    expect(neighbours(s, b1).previous).toBeNull();
    expect(neighbours(s, b5).next).toBeNull();
    expect(neighbours(s, b2)).toEqual({ previous: null, next: null });
  });

  it("does not take a board of the same terminal with another start as a neighbour", () => {
    const old8 = board(BASE + 500, 10, { terminal: 1, started: 8 });
    const b1 = board(BASE + 1000, 1, { terminal: 1, started: 9 });
    const b3 = board(BASE + 3000, 3, { terminal: 1, started: 9 });
    const b5 = board(BASE + 5000, 5, { terminal: 1, started: 9 });
    const new8 = board(BASE + 6000, 11, { terminal: 1, started: 8 });
    const s = space([new8, b5, b3, b1, old8]);
    expect(neighbours(s, b3)).toEqual({ previous: b1, next: b5 });
    expect(neighbours(s, b1).previous).toBeNull();
    expect(neighbours(s, b5).next).toBeNull();
    expect(neighbours(s, old8)).toEqual({ previous: null, next: new8 });
    expect(neighbours(s, new8)).toEqual({ previous: old8, next: null });
  });

  it("reads seconds from a board id and nothing from another form", () => {
    expect(boardTime("1767225600000-00000000-1")).toBe(1767225600);
    expect(boardTime("b1")).toBeNull();
    expect(boardTime("1767225600000")).toBeNull();
    expect(boardTime("1767225600000-00000000")).toBeNull();
  });

  it("shows an earlier board in the panel of its terminal and start, keeping its id and zoom", () => {
    const oldState = { id: board(BASE, 1).id, terminal: 7, started: 5, title: "Old", text: "/s/old.md", html: "/s/old.html", zoom: 1.5 };
    const tree = { type: "panel", id: "p1", kind: "board", state: oldState };
    const tab = { id: "t1", title: "Old", tree, focus: "p1", zoom: false };
    const ws = { version: 1, activeSpace: "s1", closedTabs: [], spaces: [space([], [tab])] };
    const nextBoard = board(BASE + 1000, 2, { title: "New", terminal: 7, started: 5 });
    const result = showBoard(ws, "s1", nextBoard);
    const nextTab = result.ws.spaces[0].tabs[0];
    const nextPanel = nextTab.tree;
    expect(nextPanel.id).toBe("p1");
    expect(nextPanel.state).toMatchObject({ id: nextBoard.id, terminal: 7, started: 5, title: "New", text: nextBoard.text, html: nextBoard.html, zoom: 1.5 });
    expect(nextTab.title).toBe("New");
    expect(result).toEqual({ ws: expect.any(Object), tabId: "t1", panelId: "p1" });
  });

  it("changes nothing when the Space has no board panel for that terminal and start", () => {
    const tree = { type: "panel", id: "p1", kind: "board", state: { id: board(BASE, 1).id, terminal: 7, started: 9, title: "Old", text: null, html: null } };
    const tab = { id: "t1", title: "Old", tree, focus: "p1", zoom: false };
    const ws = { version: 1, activeSpace: "s1", closedTabs: [], spaces: [space([], [tab])] };
    const earlier = board(BASE + 1000, 2, { terminal: 7, started: 5 });
    expect(showBoard(ws, "s1", earlier)).toEqual({ ws, tabId: null });
  });

  const panelOf = (b, id = "p1") => ({ type: "panel", id, kind: "board", state: { ...b, agent: undefined, zoom: 1.5 } });
  const tabOf = (tree) => ({ id: "t1", title: "Board 1", tree, focus: tree.id, zoom: false });

  it("keeps description, change and expiry, and nothing of them for a board of before", () => {
    const old = board(BASE, 1);
    const full = board(BASE, 2, { description: "x".repeat(300), updated: BASE + 5, expires: BASE + 9 });
    const wrong = board(BASE, 3, { description: 4, updated: "1", liveAt: 0, expires: -1 });
    const [a, b, c] = cleanBoards([old, full, wrong]);
    expect(Object.keys(a)).toEqual(Object.keys(old));
    expect(b).toMatchObject({ updated: BASE + 5, expires: BASE + 9 });
    expect(b.description).toHaveLength(200);
    expect(cleanBoards([{ ...full, description: "😀".repeat(200) }])[0].description).toBe("😀".repeat(200));
    expect(Object.keys(c)).toEqual(Object.keys(old));
  });

  it("merges two windows by the newest change, whichever had it", () => {
    const old = board(BASE, 1);
    const changed = { ...old, title: "Changed", updated: BASE + 10 };
    const again = { ...old, title: "Again", updated: BASE + 20 };
    expect(mergeBoards([old], [changed])).toEqual([changed]);
    expect(mergeBoards([again], [changed])).toEqual([again]);
    expect(mergeBoards([changed], [old, board(BASE + 1, 2)]).map((b) => b.title)).toEqual(["Board 2", "Changed"]);
  });

  it("changes a board in its list and its panel, with another key and the same zoom", () => {
    const old = board(BASE, 1);
    const ws = { spaces: [space([old], [tabOf(panelOf(old))]), { ...space([old]), id: "s2", host: "pi" }] };
    const changed = { ...old, title: "Changed", updated: BASE + 10, liveAt: BASE + 10 };
    const next = updateBoard(ws, changed);
    expect(next.spaces[0].boards).toEqual([changed]);
    expect(next.spaces[0].tabs[0]).toMatchObject({ title: "Changed", tree: { id: "p1", state: { id: old.id, title: "Changed", zoom: 1.5 } } });
    expect(boardKey(next.spaces[0].tabs[0].tree.state)).not.toBe(boardKey(old));
    expect(next.spaces[1]).toBe(ws.spaces[1]);
  });

  it("brings a panel up to its list, and never back", () => {
    const old = board(BASE, 1);
    const changed = { ...old, title: "Changed", updated: BASE + 10 };
    expect(refreshBoards(space([changed], [tabOf(panelOf(old))])).tabs[0].tree.state.title).toBe("Changed");
    expect(refreshBoards(space([old], [tabOf(panelOf(changed))])).tabs[0].tree.state.title).toBe("Changed");
  });

  it("lists an open board as its panel has it when an older capy took its change from the list", () => {
    const old = board(BASE, 1);
    const changed = { ...old, title: "Changed", updated: BASE + 10, liveAt: BASE + 10 };
    expect(boardsOf(space([old], [tabOf(panelOf(changed))]))).toEqual([changed]);
  });

  it("leaves nothing of the board that was in the panel", () => {
    const changed = board(BASE, 1, { description: "Old", updated: BASE + 10, expires: BASE + 20 });
    const { ws } = showBoard({ spaces: [space([], [tabOf(panelOf(changed))])] }, "s1", board(BASE + 1, 2));
    expect(Object.keys(ws.spaces[0].tabs[0].tree.state).sort()).toEqual(["html", "id", "started", "terminal", "text", "title", "zoom"]);
  });
});
