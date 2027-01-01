import { describe, expect, it } from "vitest";
import { findPanel, panel, panels, split } from "@/layout/model.js";
import {
  activeSpace, activeTab, barTabs, closePanel, closeTab, currentTab, cycleMru, deserialize,
  emptyWorkspace, focusPanel, gotoTab, isTabShown, mergeSpace, movePanel, moveTab, newSpace, pinnedTab,
  reopenTab, selectTab, serialize, spaceUi, updateSpaceUi,
} from "@/layout/workspace.js";
import { handleControl } from "@/control/handlers.js";
import { switchEntries } from "@/palette/sources.js";

const base = () => emptyWorkspace("/home/u");
const panelIds = (tab) => panels(tab.tree).map((p) => p.id);
const allPanelIds = (space) => space.tabs.flatMap(panelIds);

function seeded(seed) {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 0x100000000;
  };
}

function tabOf(id, panelList, extra = {}) {
  let tree = panelList[0];
  for (const p of panelList.slice(1)) tree = split(tree, panelList[0].id, p, "row");
  return { id, title: null, tree, focus: panelList[0].id, zoom: false, ...extra };
}

function makeSpace({ id = "w-main", name = "main", cwd = "/home/u", tabs, activeTab: active, mru, ui = {}, ...rest }) {
  const firstNormal = tabs.find((t) => !t.pinned) ?? tabs[0];
  return {
    id,
    name,
    cwd,
    tabs,
    activeTab: active ?? firstNormal.id,
    mru: mru ?? tabs.map((t) => t.id),
    explorer: [],
    ui: { mode: "normal", filesOpen: true, leftView: "explorer", gitOpen: false, gitFollow: "space", ...ui },
    ...rest,
  };
}

function workspaceOf(...spaces) {
  return { version: 1, spaces, activeSpace: spaces[0].id, closedTabs: [] };
}

function threeWithBar() {
  const t1 = tabOf("t1", [panel("terminal", { cwd: "/1" })]);
  const t2 = tabOf("t2", [panel("terminal", { cwd: "/2" })]);
  const t3 = tabOf("t3", [panel("terminal", { cwd: "/3" })]);
  const barPanel = panel("terminal", { cwd: "/bar" });
  const bar = tabOf("bar", [barPanel], { pinned: true });
  const space = makeSpace({
    tabs: [t1, bar, t2, t3],
    activeTab: t2.id,
    mru: [bar.id, t2.id, t1.id, t3.id],
    ui: { sideOpen: true },
  });
  return { ws: workspaceOf(space), t1, t2, t3, bar, barPanel };
}

describe("pinning panels to the bar", () => {
  it("pins one of two panels without changing the active tab", () => {
    const first = panel("terminal", { cwd: "/a", sessionId: 1 });
    const second = panel("terminal", { cwd: "/b", sessionId: 2 });
    const source = tabOf("t1", [first, second]);
    let ws = workspaceOf(makeSpace({ tabs: [source] }));
    const expected = structuredClone(findPanel(source.tree, second.id));

    ws = movePanel(ws, second.id, { kind: "pinned" });
    const space = activeSpace(ws);
    const bar = pinnedTab(space);

    expect(bar).not.toBeNull();
    expect(bar.pinned).toBe(true);
    expect(findPanel(bar.tree, second.id)).toEqual(expected);
    const remaining = space.tabs.find((t) => t.id === source.id);
    expect(remaining).toBeTruthy();
    expect(panelIds(remaining)).toEqual([first.id]);
    expect(spaceUi(space).sideOpen).toBe(true);
    expect(space.isSideFocused).toBe(true);
    expect(currentTab(ws).id).toBe(bar.id);
    expect(activeTab(ws).id).toBe(source.id);
    expect(space.activeTab).toBe(source.id);
  });

  it("removes a tab whose only panel is pinned and activates another", () => {
    const p1 = panel("terminal", { cwd: "/1" });
    const p2 = panel("terminal", { cwd: "/2" });
    const t1 = tabOf("t1", [p1]);
    const t2 = tabOf("t2", [p2]);
    let ws = workspaceOf(makeSpace({ tabs: [t1, t2], activeTab: t1.id }));

    ws = movePanel(ws, p1.id, { kind: "pinned" });
    const space = activeSpace(ws);

    expect(barTabs(space).map((t) => t.id)).toEqual([t2.id]);
    expect(space.tabs.some((t) => t.id === t1.id)).toBe(false);
    expect(activeTab(ws).id).toBe(t2.id);
    expect(findPanel(pinnedTab(space).tree, p1.id)).not.toBeNull();
  });

  it("opens a new terminal tab when the only tab's only panel is pinned", () => {
    const p = panel("terminal", { cwd: "/only" });
    const only = tabOf("only", [p]);
    let ws = workspaceOf(makeSpace({ tabs: [only] }));

    ws = movePanel(ws, p.id, { kind: "pinned" });
    const space = activeSpace(ws);
    const normals = barTabs(space);

    expect(normals).toHaveLength(1);
    expect(space.tabs.some((t) => t.id === "only")).toBe(false);
    const fresh = normals[0];
    expect(fresh.id).not.toBe("only");
    expect(fresh.pinned).not.toBe(true);
    expect(panelIds(fresh)).toHaveLength(1);
    expect(panelIds(fresh)[0]).not.toBe(p.id);
    expect(space.activeTab).toBe(fresh.id);
    expect(findPanel(pinnedTab(space).tree, p.id)).not.toBeNull();
  });

  it("pins a second panel beside the first in the same bar", () => {
    const p1 = panel("terminal", { cwd: "/1" });
    const p2 = panel("terminal", { cwd: "/2" });
    const p3 = panel("terminal", { cwd: "/3" });
    const t1 = tabOf("t1", [p1, p2]);
    const t2 = tabOf("t2", [p3]);
    let ws = workspaceOf(makeSpace({ tabs: [t1, t2], activeTab: t1.id }));

    ws = movePanel(ws, p2.id, { kind: "pinned" });
    ws = movePanel(ws, p3.id, { kind: "pinned" });
    const space = activeSpace(ws);
    const bars = space.tabs.filter((t) => t.pinned === true);

    expect(bars).toHaveLength(1);
    const bar = pinnedTab(space);
    expect(bar.id).toBe(bars[0].id);
    expect(new Set(panelIds(bar))).toEqual(new Set([p2.id, p3.id]));
    expect(panelIds(bar)).toHaveLength(2);
    expect(findPanel(bar.tree, p2.id).state).toEqual(p2.state);
    expect(findPanel(bar.tree, p3.id).state).toEqual(p3.state);
    expect(barTabs(space).map((t) => t.id)).toEqual([t1.id]);
    expect(activeTab(ws).id).toBe(t1.id);
  });

  it("unpins to an existing tab and clears side focus", () => {
    const normalPanel = panel("terminal", { cwd: "/tab" });
    const barPanel = panel("terminal", { cwd: "/bar", sessionId: 9 });
    const normal = tabOf("t1", [normalPanel]);
    const bar = tabOf("bar", [barPanel], { pinned: true });
    let ws = workspaceOf(makeSpace({
      tabs: [normal, bar],
      activeTab: normal.id,
      ui: { sideOpen: true },
      isSideFocused: true,
    }));

    ws = movePanel(ws, barPanel.id, { kind: "tab", tabId: normal.id });
    const space = activeSpace(ws);
    const target = space.tabs.find((t) => t.id === normal.id);

    expect(pinnedTab(space)).toBeNull();
    expect(space.tabs.filter((t) => t.pinned)).toHaveLength(0);
    expect(target.focus).toBe(barPanel.id);
    expect(panelIds(target)).toHaveLength(2);
    expect(panelIds(target)).toEqual(expect.arrayContaining([normalPanel.id, barPanel.id]));
    expect(findPanel(target.tree, barPanel.id).state).toEqual(barPanel.state);
    expect(space.isSideFocused).toBeFalsy();
    expect(activeTab(ws).id).toBe(normal.id);
  });

  it("unpins to a new tab", () => {
    const normalPanel = panel("terminal", { cwd: "/tab" });
    const barPanel = panel("terminal", { cwd: "/bar", sessionId: 9 });
    const normal = tabOf("t1", [normalPanel]);
    const bar = tabOf("bar", [barPanel], { pinned: true });
    let ws = workspaceOf(makeSpace({
      id: "w-unpin",
      tabs: [normal, bar],
      activeTab: normal.id,
      ui: { sideOpen: true },
      isSideFocused: true,
    }));

    ws = movePanel(ws, barPanel.id, { kind: "newTab", spaceId: "w-unpin" });
    const space = activeSpace(ws);
    const normals = barTabs(space);
    const created = normals.find((t) => t.id !== normal.id);

    expect(pinnedTab(space)).toBeNull();
    expect(normals).toHaveLength(2);
    expect(created).toBeTruthy();
    expect(panelIds(created)).toEqual([barPanel.id]);
    expect(created.focus).toBe(barPanel.id);
    expect(findPanel(created.tree, barPanel.id).state).toEqual(barPanel.state);
    expect(space.isSideFocused).toBeFalsy();
    expect(activeTab(ws).id).toBe(created.id);
  });

  it("moves a panel between two panels of the bar", () => {
    const a = panel("terminal", { cwd: "/a" });
    const b = panel("terminal", { cwd: "/b" });
    const normal = tabOf("t1", [panel("terminal", { cwd: "/tab" })]);
    const bar = tabOf("bar", [a, b], { pinned: true });
    let ws = workspaceOf(makeSpace({
      tabs: [normal, bar],
      activeTab: normal.id,
      ui: { sideOpen: true },
      isSideFocused: true,
    }));

    ws = movePanel(ws, b.id, { kind: "panel", panelId: a.id, side: "left" });
    const space = activeSpace(ws);
    const movedBar = pinnedTab(space);

    expect(space.tabs.filter((t) => t.pinned === true)).toHaveLength(1);
    expect(new Set(panelIds(movedBar))).toEqual(new Set([a.id, b.id]));
    expect(movedBar.tree.dir).toBe("row");
    expect(movedBar.tree.a.id).toBe(b.id);
    expect(movedBar.tree.b.id).toBe(a.id);
    expect(movedBar.focus).toBe(b.id);
    expect(activeTab(ws).id).toBe(normal.id);
  });

  it("keeps every panel through 200 random moves with a fixed seed", () => {
    const tabs = [];
    for (let t = 0; t < 3; t += 1) {
      const ps = [0, 1].map((i) => panel("terminal", { cwd: `/t${t}/${i}`, marker: { t, i } }));
      tabs.push(tabOf(`t${t}`, ps));
    }
    const barPanels = [0, 1].map((i) => panel("terminal", { cwd: `/bar/${i}`, marker: { bar: i } }));
    const bar = tabOf("bar", barPanels, { pinned: true });
    let ws = workspaceOf(makeSpace({ tabs: [...tabs, bar], activeTab: tabs[0].id, ui: { sideOpen: true } }));

    const initialStates = {};
    for (const tab of activeSpace(ws).tabs) {
      for (const p of panels(tab.tree)) initialStates[p.id] = structuredClone(p.state);
    }
    const initialIds = Object.keys(initialStates).sort();
    const random = seeded(0x5eed1234);
    const sides = ["left", "right", "top", "bottom", "center"];

    for (let step = 0; step < 200; step += 1) {
      const space = activeSpace(ws);
      const entries = space.tabs.flatMap((tab) => panels(tab.tree).map((p) => ({ tab, p })));
      const source = entries[Math.floor(random() * entries.length)];
      const roll = random();
      let target;

      if (roll < 0.35) {
        target = { kind: "pinned" };
      } else if (roll < 0.7) {
        const normals = barTabs(space);
        const tab = normals[Math.floor(random() * normals.length)];
        target = { kind: "tab", tabId: tab.id };
      } else {
        const others = panels(source.tab.tree).filter((p) => p.id !== source.p.id);
        target = others.length
          ? { kind: "panel", panelId: others[Math.floor(random() * others.length)].id, side: sides[Math.floor(random() * sides.length)] }
          : { kind: "pinned" };
      }

      const normalWithPanels = space.tabs.filter((t) => !t.pinned && panels(t.tree).length > 0);
      if (!source.tab.pinned && panels(source.tab.tree).length === 1 && normalWithPanels.length === 1 && target.kind === "pinned") {
        target = { kind: "tab", tabId: source.tab.id };
      }

      ws = movePanel(ws, source.p.id, target);
      const now = activeSpace(ws);

      expect(now.tabs.filter((t) => t.pinned === true).length).toBeLessThanOrEqual(1);
      expect(barTabs(now).length).toBeGreaterThanOrEqual(1);
      expect(now.activeTab).not.toBe(pinnedTab(now)?.id);
      for (const tab of now.tabs) expect(findPanel(tab.tree, tab.focus)).toBeTruthy();
      if (pinnedTab(now)) expect(panelIds(pinnedTab(now)).length).toBeGreaterThan(0);

      const seen = {};
      for (const tab of now.tabs) {
        for (const p of panels(tab.tree)) {
          expect(seen[p.id]).toBeUndefined();
          seen[p.id] = p.state;
        }
      }
      expect(Object.keys(seen).sort()).toEqual(initialIds);
      expect(seen).toEqual(initialStates);
    }
  });
});

it("adds nothing to the workspace itself", () => {
  const { ws, t1, bar } = threeWithBar();
  const moving = panelIds(t1)[0];
  const results = [
    selectTab(ws, bar.id), focusPanel(ws, t1.id, moving), closeTab(ws, t1.id), cycleMru(ws, 1), closePanel(ws, moving).ws,
    movePanel(ws, moving, { kind: "pinned" }), movePanel(ws, moving, { kind: "newTab", spaceId: activeSpace(ws).id }), reopenTab(closeTab(ws, t1.id)),
  ];
  for (const result of results) expect(Object.keys(result).sort()).toEqual(["activeSpace", "closedTabs", "spaces", "version"]);
});

it("swaps a panel of a tab with one of the bar", () => {
  const { ws, t1, barPanel } = threeWithBar();
  const moving = panelIds(t1)[0];
  const space = activeSpace(movePanel(ws, moving, { kind: "panel", panelId: barPanel.id, side: "center" }));
  expect(panelIds(pinnedTab(space))).toEqual([moving]);
  expect(panelIds(space.tabs.find((t) => t.id === t1.id))).toEqual([barPanel.id]);
});

describe("the bar is not a tab", () => {
  it("is ignored by gotoTab, cycleMru, moveTab and barTabs", () => {
    const { ws, t1, t2, t3, bar } = threeWithBar();

    expect(barTabs(activeSpace(ws)).map((t) => t.id)).toEqual([t1.id, t2.id, t3.id]);

    const byNumber = [t1, t2, t3];
    for (let n = 1; n <= 9; n += 1) {
      const expected = n >= 9 ? t3.id : (byNumber[n - 1]?.id ?? t2.id);
      expect(activeTab(gotoTab(ws, n)).id).toBe(expected);
      expect(activeTab(gotoTab(ws, n)).pinned).not.toBe(true);
    }

    const seen = [];
    let cycled = ws;
    for (let i = 0; i < 6; i += 1) {
      cycled = cycleMru(cycled, 1);
      const id = activeTab(cycled).id;
      expect(id).not.toBe(bar.id);
      expect([t1.id, t2.id, t3.id]).toContain(id);
      seen.push(id);
    }
    expect(new Set(seen)).toEqual(new Set([t1.id, t2.id, t3.id]));

    expect(moveTab(ws, bar.id, 0)).toBe(ws);
    const moved = moveTab(ws, t1.id, 2);
    expect(pinnedTab(activeSpace(moved)).id).toBe(bar.id);
    expect(barTabs(activeSpace(moved)).map((t) => t.id)).toEqual([t2.id, t3.id, t1.id]);
    expect(activeTab(moved).id).toBe(t2.id);
  });

  it("keeps the bar when closing the last normal tab and opens a fresh normal one", () => {
    const normal = tabOf("t1", [panel("terminal", { cwd: "/1" })]);
    const bar = tabOf("bar", [panel("terminal", { cwd: "/bar" })], { pinned: true });
    const ws = workspaceOf(makeSpace({
      tabs: [normal, bar],
      activeTab: normal.id,
      mru: [normal.id, bar.id],
      ui: { sideOpen: true },
    }));
    const beforeBar = structuredClone(pinnedTab(activeSpace(ws)));

    const result = closeTab(ws, normal.id);
    const space = activeSpace(result);
    const normals = barTabs(space);

    expect(pinnedTab(space)).toEqual(beforeBar);
    expect(normals).toHaveLength(1);
    expect(normals[0].id).not.toBe(normal.id);
    expect(normals[0].pinned).not.toBe(true);
    expect(space.activeTab).toBe(normals[0].id);
    expect(spaceUi(space).sideOpen).toBe(true);
  });

  it("has no switchEntries entry and is not counted as a tab", () => {
    const { ws, t1, t2, t3, bar } = threeWithBar();
    const otherTab = tabOf("other-tab", [panel("terminal", { cwd: "/other" })]);
    const other = makeSpace({ id: "w-other", name: "other", tabs: [otherTab] });
    const multi = workspaceOf(activeSpace(ws), other);

    const entries = switchEntries(multi, (tab) => tab.title ?? tab.id);
    const tabEntries = entries.filter((e) => e.kind === "tab");

    expect(tabEntries.map((e) => e.id)).not.toContain(bar.id);
    expect(new Set(tabEntries.map((e) => e.id))).toEqual(new Set([t1.id, t2.id, t3.id, otherTab.id]));
    expect(tabEntries).toHaveLength(4);

    const mainEntry = entries.find((e) => e.kind === "space" && e.id === activeSpace(ws).id);
    expect(mainEntry.detail.startsWith("3 pestañas")).toBe(true);
    const otherEntry = entries.find((e) => e.kind === "space" && e.id === other.id);
    expect(otherEntry.detail.startsWith("1 pestañas")).toBe(true);
  });
});

describe("closing and focusing panels", () => {
  it("closes bar panels while another tab is active and removes the empty bar", () => {
    const normalPanel = panel("terminal", { cwd: "/tab" });
    const normal = tabOf("t1", [normalPanel]);
    const b1 = panel("terminal", { cwd: "/b1" });
    const b2 = panel("terminal", { cwd: "/b2" });
    const bar = tabOf("bar", [b1, b2], { pinned: true });
    const ws = workspaceOf(makeSpace({
      tabs: [normal, bar],
      activeTab: normal.id,
      ui: { sideOpen: true },
      isSideFocused: true,
    }));

    const first = closePanel(ws, b1.id);
    expect(first.tabClosed).toBe(false);
    const afterOne = activeSpace(first.ws);
    const remainingBar = pinnedTab(afterOne);
    expect(remainingBar).not.toBeNull();
    expect(panelIds(remainingBar)).toEqual([b2.id]);
    expect(findPanel(remainingBar.tree, remainingBar.focus)).toBeTruthy();
    expect(activeTab(first.ws).id).toBe(normal.id);

    const last = closePanel(first.ws, b2.id);
    expect(last.tabClosed).toBe(false);
    const afterLast = activeSpace(last.ws);
    expect(pinnedTab(afterLast)).toBeNull();
    expect(afterLast.isSideFocused).toBeFalsy();
    expect(activeTab(last.ws).id).toBe(normal.id);
    expect(currentTab(last.ws).id).toBe(normal.id);
    expect(barTabs(afterLast).map((t) => t.id)).toEqual([normal.id]);
  });

  it("opens a hidden bar and gives it the keyboard when focusing a panel there from another Space", () => {
    const otherSpace = makeSpace({
      id: "w-other",
      name: "other",
      tabs: [tabOf("other-tab", [panel("terminal", { cwd: "/other" })])],
    });
    const normalPanel = panel("terminal", { cwd: "/normal" });
    const normal = tabOf("b-tab", [normalPanel]);
    const barA = panel("terminal", { cwd: "/a" });
    const barB = panel("terminal", { cwd: "/b", sessionId: 3 });
    const bar = tabOf("b-bar", [barA, barB], { pinned: true, zoom: true });
    const target = makeSpace({
      id: "w-b",
      name: "b",
      tabs: [normal, bar],
      activeTab: normal.id,
      mru: [normal.id, bar.id],
      ui: { sideOpen: false },
    });
    const ws = workspaceOf(otherSpace, target);

    const result = focusPanel(ws, bar.id, barB.id);
    const space = activeSpace(result);
    const currentBar = pinnedTab(space);

    expect(result.activeSpace).toBe("w-b");
    expect(spaceUi(space).sideOpen).toBe(true);
    expect(space.isSideFocused).toBe(true);
    expect(currentTab(result).id).toBe(bar.id);
    expect(currentBar.focus).toBe(barB.id);
    expect(currentBar.zoom).toBe(false);
    expect(activeTab(result).id).toBe(normal.id);
    expect(findPanel(currentBar.tree, barB.id).state).toEqual(barB.state);
  });

  it("clears side focus and ends zoom when focusing a normal tab from another Space", () => {
    const otherSpace = makeSpace({
      id: "w-other",
      name: "other",
      tabs: [tabOf("other-tab", [panel("terminal", { cwd: "/other" })])],
    });
    const n1 = panel("terminal", { cwd: "/n1" });
    const n2 = panel("terminal", { cwd: "/n2" });
    const normal = tabOf("b-tab", [n1, n2], { zoom: true });
    const bar = tabOf("b-bar", [panel("terminal", { cwd: "/bar" })], { pinned: true });
    const target = makeSpace({
      id: "w-b",
      name: "b",
      tabs: [normal, bar],
      activeTab: normal.id,
      ui: { sideOpen: true },
      isSideFocused: true,
    });
    const ws = workspaceOf(otherSpace, target);

    const result = focusPanel(ws, normal.id, n2.id);
    const space = activeSpace(result);
    const focused = space.tabs.find((t) => t.id === normal.id);

    expect(result.activeSpace).toBe("w-b");
    expect(space.activeTab).toBe(normal.id);
    expect(space.isSideFocused).toBeFalsy();
    expect(focused.focus).toBe(n2.id);
    expect(focused.zoom).toBe(false);
    expect(activeTab(result).id).toBe(normal.id);
  });

  it("opens the bar on selectTab without changing the active tab", () => {
    const normal = tabOf("t1", [panel("terminal", { cwd: "/tab" })]);
    const bar = tabOf("bar", [panel("terminal", { cwd: "/bar" })], { pinned: true });
    const ws = workspaceOf(makeSpace({
      tabs: [normal, bar],
      activeTab: normal.id,
      ui: { sideOpen: false },
    }));

    const result = selectTab(ws, bar.id);
    const space = activeSpace(result);

    expect(spaceUi(space).sideOpen).toBe(true);
    expect(space.activeTab).toBe(normal.id);
    expect(activeTab(result).id).toBe(normal.id);
    expect(pinnedTab(space).id).toBe(bar.id);
    expect(currentTab(result).id).toBe(bar.id);
  });
});

describe("saving and loading the bar", () => {
  it("keeps the bar, sideOpen and sideWidth but never isSideFocused", () => {
    for (const sideOpen of [true, false]) {
      const normal = tabOf("t1", [panel("terminal", { cwd: "/tab" })]);
      const barPanel = panel("terminal", { cwd: "/bar", sessionId: 12 });
      const bar = tabOf("bar", [barPanel], { pinned: true });
      const ws = workspaceOf(makeSpace({
        tabs: [normal, bar],
        activeTab: normal.id,
        ui: { sideOpen, sideWidth: 0.42 },
        isSideFocused: true,
      }));

      const json = serialize(ws);
      expect(json).not.toContain("isSideFocused");
      const restored = deserialize(json, "/home/u");
      const space = activeSpace(restored);

      expect(pinnedTab(space)).not.toBeNull();
      expect(panelIds(pinnedTab(space))).toEqual([barPanel.id]);
      expect(findPanel(pinnedTab(space).tree, barPanel.id).state).toEqual(barPanel.state);
      expect(spaceUi(space).sideOpen).toBe(sideOpen);
      expect(spaceUi(space).sideWidth).toBe(0.42);
      expect(space.isSideFocused).toBeFalsy();
    }
  });

  it("defaults sideWidth and stores side settings through updateSpaceUi", () => {
    const initial = base();
    const id = activeSpace(initial).id;
    expect(spaceUi(activeSpace(initial)).sideWidth).toBe(0.35);

    let ws = updateSpaceUi(initial, id, { sideOpen: true, sideWidth: 0.5 });
    expect(spaceUi(activeSpace(ws))).toMatchObject({ sideOpen: true, sideWidth: 0.5 });
    const same = ws;
    expect(updateSpaceUi(ws, id, { sideOpen: true, sideWidth: 0.5 })).toBe(same);

    ws = updateSpaceUi(ws, id, { sideWidth: 0.99 });
    expect(spaceUi(activeSpace(ws)).sideWidth).toBe(0.6);
    ws = updateSpaceUi(ws, id, { sideWidth: -2 });
    expect(spaceUi(activeSpace(ws)).sideWidth).toBe(0.15);
    ws = updateSpaceUi(ws, id, { sideWidth: "wide" });
    expect(spaceUi(activeSpace(ws)).sideWidth).toBe(0.15);
  });

  it("keeps pinned only on the first of two pinned tabs and cleans sideWidth", () => {
    const t1 = tabOf("t1", [panel("terminal", { cwd: "/1" })]);
    const t2 = tabOf("t2", [panel("terminal", { cwd: "/2" })]);
    const ws = workspaceOf(makeSpace({ tabs: [t1, t2], activeTab: t2.id, mru: [t2.id, t1.id] }));
    const raw = JSON.parse(serialize(ws));
    raw.spaces[0].tabs[0].pinned = true;
    raw.spaces[0].tabs[1].pinned = true;

    const space = activeSpace(deserialize(JSON.stringify(raw), "/home/u"));
    expect(space.tabs[0].pinned).toBe(true);
    expect(space.tabs[1].pinned).not.toBe(true);
    expect(pinnedTab(space).id).toBe("t1");
    expect(space.tabs.filter((t) => t.pinned === true)).toHaveLength(1);

    for (const [rawWidth, expected] of [[0.9, 0.6], [-1, 0.15], ["wide", 0.35], [null, 0.35]]) {
      const adjusted = JSON.parse(serialize(base()));
      adjusted.spaces[0].ui = { ...(adjusted.spaces[0].ui ?? {}), sideWidth: rawWidth };
      const loaded = activeSpace(deserialize(JSON.stringify(adjusted), "/home/u"));
      expect(spaceUi(loaded).sideWidth).toBe(expected);
    }
  });

  it("makes a pinned only tab normal when loading", () => {
    const p = panel("terminal", { cwd: "/only" });
    const ws = workspaceOf(makeSpace({ tabs: [tabOf("only", [p])] }));
    const raw = JSON.parse(serialize(ws));
    raw.spaces[0].tabs[0].pinned = true;

    const space = activeSpace(deserialize(JSON.stringify(raw), "/home/u"));
    expect(pinnedTab(space)).toBeNull();
    expect(space.tabs).toHaveLength(1);
    expect(space.tabs[0].pinned).not.toBe(true);
    expect(space.tabs[0].id).toBe("only");
    expect(panelIds(space.tabs[0])).toEqual([p.id]);
    expect(space.activeTab).toBe("only");
  });

  it("opens a file without pinned bars or side settings just as before", () => {
    const p = panel("terminal", { cwd: "/u", sessionId: 3 });
    const ws = workspaceOf(makeSpace({
      id: "w-old",
      name: "old",
      cwd: "/home/u",
      tabs: [tabOf("t1", [p])],
      activeTab: "t1",
    }));
    const raw = JSON.parse(serialize(ws));
    const oldUi = { mode: "editor", filesOpen: false, gitOpen: true, leftView: "search", gitFollow: "terminal" };
    raw.spaces[0].ui = oldUi;
    for (const tab of raw.spaces[0].tabs) delete tab.pinned;
    delete raw.spaces[0].isSideFocused;
    delete raw.isSideFocused;

    const space = activeSpace(deserialize(JSON.stringify(raw), "/home/u"));
    expect(pinnedTab(space)).toBeNull();
    expect(space.tabs).toEqual(raw.spaces[0].tabs);
    expect(space.ui).toEqual(oldUi);
    expect(spaceUi(space).sideWidth).toBe(0.35);
    expect(panelIds(space.tabs[0])).toEqual([p.id]);
    expect(findPanel(space.tabs[0].tree, p.id).state).toEqual(p.state);
    expect(space.activeTab).toBe("t1");
    expect(space.mru).toEqual(["t1"]);
  });
});

describe("merging pinned bars", () => {
  it("merges a bar here and another there into one bar without losing panels", () => {
    const original = newSpace("pi", "/home/pi", "pi");
    const basePanel = panel("terminal", { cwd: "/base" });
    const baseTab = tabOf(original.tabs[0].id, [basePanel]);
    const baseSpace = { ...original, tabs: [baseTab] };
    const l1 = panel("terminal", { cwd: "/l1" });
    const l2 = panel("terminal", { cwd: "/l2" });
    const r1 = panel("terminal", { cwd: "/r1" });
    const r2 = panel("terminal", { cwd: "/r2" });
    const local = { ...baseSpace, tabs: [baseTab, tabOf("bar-local", [l1, l2], { pinned: true })] };
    const remote = { ...baseSpace, tabs: [baseTab, tabOf("bar-remote", [r1, r2], { pinned: true })] };

    const merged = mergeSpace(local, remote, baseSpace);
    const bars = merged.tabs.filter((t) => t.pinned === true);
    const union = [basePanel, l1, l2, r1, r2].map((p) => p.id).sort();
    const mergedIds = allPanelIds(merged);

    expect(bars).toHaveLength(1);
    expect(pinnedTab(merged)).toBe(bars[0]);
    expect(mergedIds.slice().sort()).toEqual(union);
    expect(mergedIds).toHaveLength(union.length);
    for (const p of [basePanel, l1, l2, r1, r2]) {
      const tab = merged.tabs.find((t) => findPanel(t.tree, p.id));
      expect(tab).toBeTruthy();
      expect(findPanel(tab.tree, p.id).state).toEqual(p.state);
    }
  });

  it("keeps in the bar what was pinned here to a bar that both had", () => {
    const original = newSpace("pi", "/home/pi", "pi");
    const shared = panel("terminal", { cwd: "/shared" });
    const mine = panel("terminal", { cwd: "/mine" });
    const barWith = (id, list) => ({ ...original, tabs: [...original.tabs, tabOf(id, list, { pinned: true })] });
    const base = barWith("bar", [shared]);
    const local = barWith("bar", [shared, mine]);

    expect(panelIds(pinnedTab(mergeSpace(local, structuredClone(base), base)))).toEqual([shared.id, mine.id]);

    const theirs = panel("terminal", { cwd: "/theirs" });
    const merged = mergeSpace(local, barWith("bar-new", [theirs]), base);
    expect(panelIds(pinnedTab(merged))).toEqual([theirs.id, mine.id]);
    expect(merged.tabs).toHaveLength(2);
  });

  it("rescues what was pinned here when the host took its bar away", () => {
    const original = newSpace("pi", "/home/pi", "pi");
    const shared = panel("terminal", { cwd: "/shared" });
    const mine = panel("terminal", { cwd: "/mine" });
    const barWith = (list) => ({ ...original, tabs: [...original.tabs, tabOf("bar", list, { pinned: true })] });
    const merged = mergeSpace(barWith([shared, mine]), structuredClone(original), barWith([shared]), new Set(), "Recuperados");
    expect(merged.tabs.find((t) => t.title === "Recuperados") && allPanelIds(merged)).toContain(mine.id);
    expect(allPanelIds(merged)).not.toContain(shared.id);
  });

  it("keeps a bar added here when the host has none", () => {
    const original = newSpace("pi", "/home/pi", "pi");
    const localPanel = panel("terminal", { cwd: "/mine" });
    const local = { ...original, tabs: [...original.tabs, tabOf("bar-local", [localPanel], { pinned: true })] };
    const remote = structuredClone(original);

    const merged = mergeSpace(local, remote, original);
    const bar = pinnedTab(merged);

    expect(bar).not.toBeNull();
    expect(panelIds(bar)).toEqual([localPanel.id]);
    expect(merged.tabs.filter((t) => t.pinned === true)).toHaveLength(1);
  });

  it("drops a bar the host removed unless a panel has unsaved changes", () => {
    const original = newSpace("pi", "/home/pi", "pi");
    const savedPanel = panel("editor", { path: "/home/pi/a.txt" });
    const bar = tabOf("bar-1", [savedPanel], { pinned: true });
    const baseSpace = { ...original, tabs: [...original.tabs, bar] };
    const local = structuredClone(baseSpace);
    const remote = structuredClone(original);

    const merged = mergeSpace(local, remote, baseSpace);
    expect(pinnedTab(merged)).toBeNull();
    expect(allPanelIds(merged)).not.toContain(savedPanel.id);

    const kept = mergeSpace(local, remote, baseSpace, new Set([savedPanel.id]), "Recuperados");
    expect(pinnedTab(kept)).toBeNull();
    const rescued = kept.tabs.find((t) => findPanel(t.tree, savedPanel.id));
    expect(rescued).toBeTruthy();
    expect(rescued.pinned).not.toBe(true);
    expect(findPanel(rescued.tree, savedPanel.id).state).toEqual(savedPanel.state);
  });

  it("ignores isSideFocused of the host", () => {
    const original = newSpace("pi", "/home/pi", "pi");
    const local = structuredClone(original);
    const remote = { ...structuredClone(original), isSideFocused: true };

    const merged = mergeSpace(local, remote, original);
    expect(merged.isSideFocused).toBeFalsy();

    const pinnedHere = { ...original, tabs: [...original.tabs, tabOf("bar", [panel("terminal", { cwd: "/bar" })], { pinned: true })] };
    expect(mergeSpace({ ...pinnedHere, isSideFocused: true }, structuredClone(pinnedHere), pinnedHere).isSideFocused).toBe(true);
  });
});

describe("reopening tabs", () => {
  it("never reopens a closed normal tab as pinned", () => {
    const normalPanel = panel("terminal", { cwd: "/normal" });
    const normal = tabOf("normal", [normalPanel]);
    const barPanel = panel("terminal", { cwd: "/bar" });
    const bar = tabOf("bar", [barPanel], { pinned: true });
    const ws = workspaceOf(makeSpace({
      tabs: [normal, bar],
      activeTab: normal.id,
      ui: { sideOpen: true },
    }));

    const closed = closeTab(ws, normal.id);
    const reopened = reopenTab(closed);
    const space = activeSpace(reopened);
    const restored = space.tabs.find((t) => t.id === normal.id);

    expect(restored).toBeTruthy();
    expect(restored.pinned).not.toBe(true);
    expect(space.tabs.filter((t) => t.pinned === true)).toHaveLength(1);
    expect(pinnedTab(space).id).toBe(bar.id);
    expect(activeTab(reopened).id).toBe(normal.id);

    const stale = structuredClone(closed);
    stale.closedTabs[0].tab.pinned = true;
    const fromStale = reopenTab(stale);
    const staleSpace = activeSpace(fromStale);
    const staleTab = staleSpace.tabs.find((t) => t.id === normal.id);

    expect(staleTab).toBeTruthy();
    expect(staleTab.pinned).not.toBe(true);
    expect(staleSpace.tabs.filter((t) => t.pinned === true)).toHaveLength(1);
    expect(pinnedTab(staleSpace).id).toBe(bar.id);
  });
});

describe("the bar for an agent", () => {
  const ask = (ws, command, args) => handleControl({ ws, request: { command, args, session: null, cwd: "/home/u" }, now: 0, agentEntries: [], agentOf: () => null, labelFor: (t) => t.id });

  it("is in view only while it is open", () => {
    const { ws, t2, bar } = threeWithBar();
    const hidden = updateSpaceUi(ws, ws.activeSpace, { sideOpen: false });
    expect([t2.id, bar.id].map((id) => isTabShown(ws, id))).toEqual([true, true]);
    expect([t2.id, bar.id].map((id) => isTabShown(hidden, id))).toEqual([true, false]);
  });

  it("is in view in the compact window only with the keyboard", () => {
    const { ws, t2, bar } = threeWithBar();
    const open = selectTab(ws, bar.id);
    expect([ws, open].map((w) => isTabShown(selectTab(w, w === ws ? t2.id : bar.id), bar.id, true))).toEqual([false, true]);
    expect(isTabShown(open, t2.id, true)).toBe(false);
    const away = selectTab(ws, t2.id);
    const go = (isCompact) => handleControl({ ws: away, isCompact, request: { command: "focus", args: { tab: bar.id }, session: null, cwd: "/home/u" }, now: 0, agentEntries: [], agentOf: () => null, labelFor: (t) => t.id });
    expect(go(true).ws && currentTab(go(true).ws).id).toBe(bar.id);
    expect(go(false).ws).toBeUndefined();
  });

  it("is opened by focus, and told as the side bar", () => {
    const { ws, t2, bar } = threeWithBar();
    const hidden = updateSpaceUi(ws, ws.activeSpace, { sideOpen: false });
    const result = ask(hidden, "focus", { tab: bar.id });
    expect(currentTab(result.ws).id).toBe(bar.id);
    expect(activeTab(result.ws).id).toBe(t2.id);
    const told = ask(ws, "spaces", {}).reply.data.spaces[0].tabs;
    expect(told.filter((t) => t.pinned).map((t) => t.id)).toEqual([bar.id]);
  });
});
