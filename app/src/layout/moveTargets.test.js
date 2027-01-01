import { describe, expect, it } from "vitest";
import { panel, split } from "@/layout/model.js";
import { activeSpace, movePanel } from "@/layout/workspace.js";
import { moveTargets } from "@/layout/moveTargets.js";

function tabOf(id, panelList, extra = {}) {
  let tree = panelList[0];
  for (const p of panelList.slice(1)) tree = split(tree, panelList[0].id, p, "row");
  return { id, title: null, tree, focus: panelList[0].id, zoom: false, ...extra };
}

function makeSpace({ id = "w-main", name = "main", cwd = "/home/u", tabs, activeTab, mru, ...rest }) {
  const normal = tabs.filter((t) => !t.pinned);
  return {
    id,
    name,
    cwd,
    tabs,
    activeTab: activeTab ?? normal[0].id,
    mru: mru ?? normal.map((t) => t.id),
    explorer: [],
    ui: { mode: "normal", filesOpen: true, leftView: "explorer", gitOpen: false, gitFollow: "space", sideOpen: true, sideWidth: 0.35 },
    ...rest,
  };
}

function workspaceOf(space) {
  return { version: 1, spaces: [space], activeSpace: space.id, closedTabs: [] };
}

describe("moveTargets", () => {
  it("offers the bar, a new tab and each other tab of the tab bar in order", () => {
    const p1 = panel("terminal", { cwd: "/1" });
    const p2 = panel("terminal", { cwd: "/2" });
    const t1 = tabOf("t1", [p1, p2]);
    const t2 = tabOf("t2", [panel("terminal", { cwd: "/3" })]);
    const t3 = tabOf("t3", [panel("terminal", { cwd: "/4" })]);
    const space = makeSpace({ tabs: [t1, t2, t3] });

    expect(moveTargets(space, p1.id)).toEqual([
      { id: "pinned", target: { kind: "pinned" }, tab: null },
      { id: "newTab", target: { kind: "newTab", spaceId: space.id }, tab: null },
      { id: "t2", target: { kind: "tab", tabId: "t2" }, tab: t2 },
      { id: "t3", target: { kind: "tab", tabId: "t3" }, tab: t3 },
    ]);
  });

  it("omits the new tab when the panel is the only one of its tab", () => {
    const p1 = panel("terminal", { cwd: "/1" });
    const t1 = tabOf("t1", [p1]);
    const t2 = tabOf("t2", [panel("terminal", { cwd: "/2" })]);
    const t3 = tabOf("t3", [panel("terminal", { cwd: "/3" })]);
    const space = makeSpace({ tabs: [t1, t2, t3] });

    expect(moveTargets(space, p1.id)).toEqual([
      { id: "pinned", target: { kind: "pinned" }, tab: null },
      { id: "t2", target: { kind: "tab", tabId: "t2" }, tab: t2 },
      { id: "t3", target: { kind: "tab", tabId: "t3" }, tab: t3 },
    ]);
  });

  it("offers unpin, a new tab and every normal tab but the active one for a panel of the bar", () => {
    const barPanel = panel("terminal", { cwd: "/bar" });
    const bar = tabOf("bar", [barPanel], { pinned: true });
    const t1 = tabOf("t1", [panel("terminal", { cwd: "/1" })]);
    const t2 = tabOf("t2", [panel("terminal", { cwd: "/2" })]);
    const t3 = tabOf("t3", [panel("terminal", { cwd: "/3" })]);
    const space = makeSpace({ tabs: [t1, bar, t2, t3], activeTab: "t2", ui: { sideOpen: true } });

    expect(moveTargets(space, barPanel.id)).toEqual([
      { id: "unpin", target: { kind: "tab", tabId: "t2" }, tab: null },
      { id: "newTab", target: { kind: "newTab", spaceId: space.id }, tab: null },
      { id: "t1", target: { kind: "tab", tabId: "t1" }, tab: t1 },
      { id: "t3", target: { kind: "tab", tabId: "t3" }, tab: t3 },
    ]);
  });

  it("returns nothing for a panel that is not in the space", () => {
    const t1 = tabOf("t1", [panel("terminal", { cwd: "/1" })]);
    const t2 = tabOf("t2", [panel("terminal", { cwd: "/2" })]);
    const space = makeSpace({ tabs: [t1, t2] });

    expect(moveTargets(space, "missing")).toEqual([]);
  });

  it("returns nothing for a panel that lives in another space", () => {
    const p1 = panel("terminal", { cwd: "/1" });
    const t1 = tabOf("t1", [p1]);
    const t2 = tabOf("t2", [panel("terminal", { cwd: "/2" })]);
    const space = makeSpace({
      id: "w-other",
      tabs: [t2],
    });

    expect(moveTargets(space, p1.id)).toEqual([]);
  });

  it("makes movePanel change the workspace for every result", () => {
    const p1 = panel("terminal", { cwd: "/1" });
    const p2 = panel("terminal", { cwd: "/2" });
    const only = panel("terminal", { cwd: "/only" });
    const b1 = panel("terminal", { cwd: "/bar/1" });
    const b2 = panel("terminal", { cwd: "/bar/2" });
    const t1 = tabOf("t1", [p1, p2]);
    const tOnly = tabOf("t-only", [only]);
    const t2 = tabOf("t2", [panel("terminal", { cwd: "/3" })]);
    const t3 = tabOf("t3", [panel("terminal", { cwd: "/4" })]);
    const bar = tabOf("bar", [b1, b2], { pinned: true });
    const space = makeSpace({ tabs: [t1, tOnly, bar, t2, t3], activeTab: "t1", ui: { sideOpen: true } });
    const ws = workspaceOf(space);

    for (const panelId of [p1.id, only.id, b1.id]) {
      const targets = moveTargets(activeSpace(ws), panelId);
      expect(targets.length, panelId).toBeGreaterThan(0);
      for (const entry of targets) {
        expect(movePanel(ws, panelId, entry.target), `${panelId} → ${entry.id}`).not.toBe(ws);
      }
    }
  });
});
