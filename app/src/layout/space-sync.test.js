import { describe, expect, it } from "vitest";
import { panel, panels } from "@/layout/model.js";
import { mergeSpace, newSpace, newTab } from "@/layout/workspace.js";
import { adoptedWorkspace, hostedSpaces, layoutChanged, missingSpaces, reconcile, spaceJson } from "@/layout/space-sync.js";

const ids = (space) => space.tabs.map((t) => panels(t.tree).map((p) => p.id));
const withTab = (space, tab) => ({ ...space, tabs: [...space.tabs, tab] });
const withPanel = (space, tabIndex, p) => ({
  ...space,
  tabs: space.tabs.map((t, i) => (i === tabIndex ? { ...t, tree: { type: "split", id: `s-${p.id}`, dir: "row", ratio: 0.5, a: t.tree, b: p } } : t)),
});

describe("mergeSpace", () => {
  const base = newSpace("pi", "/home/pi", "pi");

  it("keeps a tab this client added and one the host added", () => {
    const mine = newTab("/home/pi");
    const theirs = newTab("/home/pi");
    const merged = mergeSpace(withTab(base, mine), withTab(base, theirs), base);
    expect(merged.tabs.map((t) => t.id)).toEqual([base.tabs[0].id, theirs.id, mine.id]);
  });

  it("drops a tab the other device closed", () => {
    const closed = newTab("/home/pi");
    const before = withTab(base, closed);
    const merged = mergeSpace(before, base, before);
    expect(merged.tabs.map((t) => t.id)).toEqual([base.tabs[0].id]);
  });

  it("keeps a closed tab's panel that has unsaved changes here", () => {
    const editor = panel("editor", { path: "/home/pi/a.txt" });
    const closed = { ...newTab("/home/pi"), tree: editor, focus: editor.id };
    const before = withTab(base, closed);
    const merged = mergeSpace(before, base, before, new Set([editor.id]), "Recuperados");
    const rescued = merged.tabs.at(-1);
    expect(rescued.title).toBe("Recuperados");
    expect(panels(rescued.tree).map((p) => p.id)).toEqual([editor.id]);
  });

  it("moves panels split into a shared tab to a rescued tab when the host changed that tab", () => {
    const mine = panel("editor", { path: "/a" });
    const theirs = panel("terminal", { cwd: "/" });
    const merged = mergeSpace(withPanel(base, 0, mine), withPanel(base, 0, theirs), base, new Set(), "Recuperados");
    expect(ids(merged)).toEqual([[base.tabs[0].tree.id, theirs.id], [mine.id]]);
  });

  it("never duplicates a panel the host already has in another tab", () => {
    const moved = panel("editor", { path: "/a" });
    const newLocal = { ...newTab("/"), tree: { type: "split", id: "s1", dir: "row", ratio: 0.5, a: panel("terminal", {}), b: moved } };
    const remote = withTab(base, { ...newTab("/"), tree: moved, focus: moved.id });
    const merged = mergeSpace(withTab(base, newLocal), remote, base);
    expect(merged.tabs.flatMap((t) => panels(t.tree)).filter((p) => p.id === moved.id)).toHaveLength(1);
  });

  it("keeps this client's active tab and view toggles", () => {
    const mine = newTab("/");
    const local = { ...withTab(base, mine), activeTab: mine.id, ui: { ...base.ui, gitOpen: true } };
    const merged = mergeSpace(local, base, base);
    expect(merged.activeTab).toBe(mine.id);
    expect(merged.ui.gitOpen).toBe(true);
  });
});

describe("reconcile", () => {
  const local = newSpace("pi", "/home/pi", "pi");
  const json = spaceJson(local);

  it("pushes when the host has nothing yet", () => {
    expect(reconcile({ local, stored: null, synced: null, keep: new Set(), home: "/" })).toEqual({ space: local, push: true });
  });

  it("keeps local changes when nobody else saved since the last sync", () => {
    const changed = withTab(local, newTab("/"));
    const res = reconcile({ local: changed, stored: { rev: 3, json }, synced: { rev: 3, json }, keep: new Set(), home: "/" });
    expect(res).toEqual({ space: changed, push: true });
  });

  it("merges when the host moved ahead", () => {
    const theirs = withTab(local, newTab("/"));
    const res = reconcile({ local, stored: { rev: 4, json: spaceJson(theirs) }, synced: { rev: 3, json }, keep: new Set(), home: "/" });
    expect(res.space.tabs.map((t) => t.id)).toEqual(theirs.tabs.map((t) => t.id));
    expect(res.push).toBe(false);
  });

  it("falls back to the local copy when the host copy is unreadable", () => {
    expect(reconcile({ local, stored: { rev: 1, json: "{bad" }, synced: null, keep: new Set(), home: "/" }).push).toBe(true);
  });
});

describe("hostedSpaces and missingSpaces", () => {
  it("lists Spaces saved on a host by another client", () => {
    const here = newSpace("pi", "/home/pi", "pi");
    const other = newSpace("pi-2", "/home/pi", "pi");
    const elsewhere = newSpace("lab", "/", "lab");
    const ws = { spaces: [here, newSpace("local", "/")] };
    expect(hostedSpaces(ws)).toHaveLength(2);
    const stored = [here, other, elsewhere].map((s, i) => ({ id: s.id, rev: i + 1, json: spaceJson(s) }));
    expect(missingSpaces(ws, "pi", stored, "/").map(({ space }) => space.id)).toEqual([other.id]);
  });

  it("keeps local Spaces apart from Spaces another machine saved here over SSH", () => {
    const mine = newSpace("main", "/w");
    const desktop = newSpace("api", "/w/api");
    const viaSsh = newSpace("pi", "/home/pi", "pi");
    const stored = [mine, desktop, viaSsh].map((s, i) => ({ id: s.id, rev: i + 1, json: spaceJson(s) }));
    expect(missingSpaces({ spaces: [mine] }, null, stored, "/").map(({ space }) => space.id)).toEqual([desktop.id]);
  });

  it("lets a fresh client start from the Spaces this machine keeps", () => {
    const desktop = newSpace("api", "/w/api");
    const deleted = { id: "w-gone", rev: 3, json: "{}", deleted: true };
    const adopted = adoptedWorkspace([{ id: desktop.id, rev: 2, json: spaceJson(desktop) }, deleted], "/");
    expect(adopted.ws.spaces.map((s) => s.id)).toEqual([desktop.id]);
    expect(adopted.ws.activeSpace).toBe(desktop.id);
    expect(adoptedWorkspace([deleted], "/")).toBeNull();
  });
});

describe("layoutChanged", () => {
  const space = newSpace("pi", "/home/pi", "pi");
  const synced = { rev: 1, json: spaceJson(space) };

  it("ignores this client's own view state", () => {
    expect(layoutChanged({ ...space, ui: { ...space.ui, gitOpen: true }, mru: [] }, synced, "/")).toBe(false);
  });

  it("sees a new tab and an unknown host copy", () => {
    expect(layoutChanged(withTab(space, newTab("/")), synced, "/")).toBe(true);
    expect(layoutChanged(space, null, "/")).toBe(true);
  });
});

describe("a host copy cannot move a Space", () => {
  const local = newSpace("pi", "/home/pi", "pi");

  it("ignores a copy without the Space's host", () => {
    const { host: _h, ...asLocal } = withTab(local, newTab("/"));
    const res = reconcile({ local, stored: { rev: 9, json: spaceJson(asLocal) }, synced: null, keep: new Set(), home: "/" });
    expect(res.space).toBe(local);
    expect(res.space.host).toBe("pi");
  });

  it("ignores a copy for another id or host", () => {
    for (const other of [{ ...local, id: "w-other" }, { ...local, host: "lab" }]) {
      expect(reconcile({ local, stored: { rev: 9, json: spaceJson(other) }, synced: null, keep: new Set(), home: "/" }).space).toBe(local);
    }
  });

  it("keeps id and host when merging", () => {
    const merged = mergeSpace(local, { ...withTab(local, newTab("/")), host: "evil", id: "w-x" }, local);
    expect([merged.id, merged.host]).toEqual([local.id, "pi"]);
  });

  it("imports only files whose inner id matches and never more than the cap", () => {
    const inner = newSpace("pi-2", "/home/pi", "pi");
    const spoofed = [{ id: "w-file", rev: 1, json: spaceJson(inner) }];
    expect(missingSpaces({ spaces: [] }, "pi", spoofed, "/")).toEqual([]);
  });
});

describe("a host copy never moves a Space to another machine", () => {
  const local = newSpace("pi", "/home/pi", "pi");

  it("ignores a host copy without a host or naming another one", () => {
    const { host: _h, ...asLocal } = withTab(local, newTab("/"));
    for (const forged of [asLocal, { ...asLocal, host: "lab" }, { ...withTab(local, newTab("/")), id: "w-other" }]) {
      const res = reconcile({ local, stored: { rev: 9, json: spaceJson(forged) }, synced: null, keep: new Set(), home: "/" });
      expect(res).toEqual({ space: local, push: true });
    }
  });

  it("keeps this client's id and host after a merge", () => {
    const remote = { ...withTab(local, newTab("/")), host: "pi" };
    const merged = mergeSpace(local, { ...remote, host: "lab", id: "w-x" }, null);
    expect([merged.id, merged.host]).toEqual([local.id, "pi"]);
  });

  it("imports only copies whose inner id and host match the file", () => {
    const real = newSpace("ok", "/", "pi");
    const stored = [
      { id: real.id, rev: 1, json: spaceJson(real) },
      { id: "w-fake", rev: 1, json: spaceJson({ ...newSpace("x", "/", "pi"), id: local.id }) },
      { id: "w-local", rev: 1, json: spaceJson({ ...newSpace("y", "/"), id: "w-local" }) },
    ];
    expect(missingSpaces({ spaces: [local] }, "pi", stored, "/").map(({ space }) => space.id)).toEqual([real.id]);
  });

  it("caps how many Spaces one host can add", () => {
    const many = Array.from({ length: 100 }, (_, i) => {
      const s = { ...newSpace(`s${i}`, "/", "pi"), id: `w-${i}` };
      return { id: s.id, rev: 1, json: spaceJson(s) };
    });
    expect(missingSpaces({ spaces: [] }, "pi", many, "/")).toHaveLength(64);
  });
});

describe("tombstones, floats and stale revisions", () => {
  const local = newSpace("pi", "/home/pi", "pi");
  const json = spaceJson(local);

  it("removes a Space closed on another device", () => {
    expect(reconcile({ local, stored: { rev: 5, json: "", deleted: true }, synced: { rev: 4, json }, keep: new Set(), home: "/" })).toEqual({ space: null, push: false });
  });

  it("keeps a closed Space that has unsaved edits here", () => {
    const res = reconcile({ local, stored: { rev: 5, json: "", deleted: true }, synced: null, keep: new Set([local.tabs[0].tree.id]), home: "/" });
    expect(res).toEqual({ space: local, push: true });
  });

  it("does not treat a reused revision as the agreed copy", () => {
    const theirs = withTab(local, newTab("/"));
    const res = reconcile({ local, stored: { rev: 3, json: spaceJson(theirs) }, synced: { rev: 3, json }, keep: new Set(), home: "/" });
    expect(res.space.tabs.map((t) => t.id)).toEqual(theirs.tabs.map((t) => t.id));
  });

  it("ignores floating panels when looking for changes", () => {
    const floated = { ...local, tabs: local.tabs.map((t) => ({ ...t, floats: {} })) };
    expect(layoutChanged(floated, { rev: 1, json }, "/")).toBe(false);
  });

  it("keeps this client's floating panels through a merge", () => {
    const p = panel("editor", { path: "/a" });
    const tab = { ...local.tabs[0], tree: { type: "split", id: "s9", dir: "row", ratio: 0.5, a: local.tabs[0].tree, b: p } };
    const mine = { ...local, tabs: [{ ...tab, floats: { [p.id]: { x: 0, y: 0, w: 0.3, h: 0.3 } } }] };
    const merged = mergeSpace(mine, { ...local, tabs: [tab] }, null);
    expect(Object.keys(merged.tabs[0].floats)).toEqual([p.id]);
  });
});

it("keeps the answer to a question when another client saved the Space without it", () => {
  const asked = (state) => {
    const space = structuredClone(newSpace("/w"));
    space.tabs[0].tree = { type: "panel", id: "q", kind: "question", state: { id: "q1", question: "Q", ...state } };
    return { ...space, id: "s1", tabs: [{ ...space.tabs[0], id: "t1", focus: "q" }] };
  };
  const local = asked({ option: 1, draft: "mine", answered: "sent" });
  const { space } = reconcile({ local, stored: { rev: 9, json: spaceJson({ ...asked({}), name: "other" }) }, synced: { rev: 1, json: spaceJson(asked({})) }, keep: new Set(), home: "/" });
  expect(space.name).toBe("other");
  expect(space.tabs[0].tree.state).toMatchObject({ option: 1, draft: "mine", answered: "sent" });
});

it("keeps the newer question, and does not save what is only of this window", () => {
  const asked = (id, name, state = {}) => ({ ...newSpace("/w"), id: "s1", name, tabs: [{ ...newTab("/w"), id: "t1", focus: "q", tree: { type: "panel", id: "q", kind: "question", state: { id, question: id, ...state } } }] });
  const [old, local] = [asked("0001", "a", { answered: "sent" }), asked("0002", "a", { isWriting: true })];
  const { space } = reconcile({ local, stored: { rev: 9, json: spaceJson({ ...old, name: "b" }) }, synced: { rev: 1, json: spaceJson(old) }, keep: new Set(), home: "/" });
  expect([space.name, space.tabs[0].tree.state]).toEqual(["b", { id: "0002", question: "0002", isWriting: true }]);
  expect(spaceJson(local)).not.toContain("isWriting");
});

it("takes the answer that another client changed when this window did not", () => {
  const asked = (state) => ({ ...newSpace("/w"), id: "s1", name: "a", tabs: [{ ...newTab("/w"), id: "t1", focus: "q", tree: { type: "panel", id: "q", kind: "question", state: { id: "0001", question: "Q", ...state } } }] });
  const local = asked({ option: 1, draft: "abc" });
  const { space } = reconcile({ local, stored: { rev: 9, json: spaceJson(asked({ option: 0, draft: "abc def" })) }, synced: { rev: 1, json: spaceJson(local) }, keep: new Set(), home: "/" });
  expect(space.tabs[0].tree.state).toMatchObject({ option: 0, draft: "abc def" });
});
