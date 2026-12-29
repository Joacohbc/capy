import { describe, expect, it } from "vitest";
import catalog from "@assets/control/commands.json";
import { HANDLERS, handleControl, resolveCaller } from "@/control/handlers.js";
import { panel, panels } from "@/layout/model.js";
import * as W from "@/layout/workspace.js";
import { previewFor, viewerFor } from "@/viewers/kinds.js";

const tabOf = (id, tree) => ({ id, title: null, tree, focus: tree.id, zoom: false });
const terminal = (id, sessionId) => ({ ...panel("terminal", { cwd: "/w", sessionId }), id });
const editor = (id, path) => ({ ...panel("editor", { path }), id });
const space = (id, name, cwd, tabs, host) => ({ id, name, cwd, ...(host ? { host } : {}), tabs, activeTab: tabs[0].id, mru: tabs.map((t) => t.id), explorer: [], ui: {} });

/** The user is in «other»; the agent runs in terminal 7 of «Work». */
function workspace() {
  return {
    version: 1,
    activeSpace: "s2",
    closedTabs: [],
    spaces: [
      space("s1", "Work", "/w", [tabOf("t1", terminal("p1", 7)), tabOf("t2", editor("p2", "/w/a.rs"))]),
      space("s2", "other", "/w/inner", [tabOf("t3", terminal("p3", 8))]),
      space("s3", "Pi", "/w", [tabOf("t4", terminal("p4", 9))], "pi"),
    ],
  };
}

const run = (command, args = {}, { session = 7, ...more } = {}, ws = workspace()) =>
  handleControl({ ws, viewerFor, previewFor, ...more, request: { command, args, session, space: more.space, cwd: more.cwd, version: "1.2.3" } });

const front = (ws) => [ws.activeSpace, ...ws.spaces.map((s) => s.activeTab)];

describe("capy ui catalogue", () => {
  it("has one handler per command", () => {
    expect(Object.keys(HANDLERS).sort()).toEqual(catalog.commands.map((c) => c.name).sort());
    expect(run("fly").reply.ok).toBe(false);
    expect(run("toString").reply.ok).toBe(false);
  });
});

describe("the caller's Space", () => {
  const find = (request) => resolveCaller(workspace(), request);
  it("is the one of its terminal, only on this machine", () => {
    expect(find({ session: 7, cwd: "/w/inner" }).tab.id).toBe("t1");
    expect(find({ session: 9 }).error).toMatch(/--space/);
  });

  it("is the deepest local folder around the caller when the terminal is unknown", () => {
    expect(find({ cwd: "/w/src" }).space.id).toBe("s1");
    expect(find({ cwd: "/w/inner/x" }).space.id).toBe("s2");
    expect(find({ cwd: "/w/inner-not" }).space.id).toBe("s1");
    expect(find({ cwd: "/elsewhere" }).error).toMatch(/--space/);
    const twice = workspace();
    twice.spaces[1].cwd = "/w";
    expect(resolveCaller(twice, { cwd: "/w" }).error).toMatch(/--space/);
  });

  it("is the named one, by id or name", () => {
    expect(find({ session: 7, space: "OTHER" })).toMatchObject({ space: { id: "s2" } });
    expect(find({ session: 7, space: "s1" }).tab.id).toBe("t1");
    expect(find({ session: 7, space: "nope" }).error).toMatch(/no Space/);
  });
});

describe("status", () => {
  it("says where the caller is", () => {
    const { reply, ws } = run("status");
    expect(reply.data).toEqual({ version: "1.2.3", space: { id: "s1", name: "Work", folder: "/w", active: false }, tab: { id: "t1", title: null }, terminal: 7 });
    expect(reply.message).toContain("Work");
    expect(ws).toBeUndefined();
  });
});

describe("open", () => {
  it("adds a tab next to the caller's without moving the user", () => {
    const before = workspace();
    const { reply, ws, notice } = run("open", { path: "/w/b.rs", line: 20 }, {}, before);
    expect(reply).toMatchObject({ ok: true, data: { space: "s1", path: "/w/b.rs", viewer: "editor" } });
    expect(front(ws)).toEqual(front(before));
    expect(ws.spaces[0].tabs.map((t) => t.id)).toEqual(["t1", reply.data.tab, "t2"]);
    expect(panels(ws.spaces[0].tabs[1].tree)[0].state).toEqual({ path: "/w/b.rs", goto: { line: 20, col: 1 } });
    expect(notice).toEqual({ kind: "file", text: "b.rs:20", tabId: reply.data.tab });
    expect(W.deserialize(W.serialize(ws), "/w").spaces[0].tabs.map((t) => t.id)).toEqual(ws.spaces[0].tabs.map((t) => t.id));
  });

  it("uses its own tab again, but not one the user changed, split or is looking at", () => {
    const first = run("open", { path: "/w/b.rs" });
    const again = (change = {}, ws = first.ws) => run("open", { path: "/w/c.rs" }, { shown: first.shown, ...change }, ws);
    const id = first.reply.data.tab;
    const reused = again();
    expect(reused.reply.data.tab).toBe(id);
    expect(reused.ws.spaces[0].tabs).toHaveLength(3);
    expect(reused.replaced).toBe(panels(first.ws.spaces[0].tabs[1].tree)[0].id);
    expect(again({ isUnsaved: () => true }).reply.data.tab).not.toBe(id);
    expect(again({}, W.selectTab(first.ws, id)).reply.data.tab).not.toBe(id);
    const split = W.selectSpace(W.splitFocused(W.selectTab(first.ws, id), editor("p9", "/w/z.rs"), "row"), "s2");
    expect(again({}, split).reply.data.tab).not.toBe(id);
    expect(again({ session: 70, space: "Work" }).reply.data.tab).not.toBe(id);
  });

  it("points at a file that is already open", () => {
    const hidden = run("open", { path: "/w/a.rs", line: 3, column: 2 });
    expect(hidden.reply.data.tab).toBe("t2");
    expect(panels(hidden.ws.spaces[0].tabs[1].tree)[0]).toMatchObject({ id: "p2", state: { goto: { line: 3, col: 2 } } });
    expect(front(hidden.ws)).toEqual(front(workspace()));

    const looking = W.selectTab(workspace(), "t2");
    const focused = run("open", { path: "/w/a.rs", line: 3 }, {}, looking);
    expect([focused.ws, focused.reveal]).toEqual([undefined, null]);
    const beside = W.splitFocused(looking, editor("p9", "/w/z.rs"), "row");
    expect(run("open", { path: "/w/a.rs", line: 3 }, {}, beside).reveal).toEqual({ panelId: "p2", line: 3, col: 1 });
  });

  it("picks the viewer as capy does", () => {
    const viewer = (args) => run("open", args).reply;
    expect(viewer({ path: "/w/n.md" }).data.viewer).toBe("markdown");
    expect(viewer({ path: "/w/n.md", line: 2 }).data.viewer).toBe("editor");
    expect(viewer({ path: "/w/n.html" }).data.viewer).toBe("editor");
    expect(viewer({ path: "/w/n.html", preview: true }).data.viewer).toBe("html");
    expect(viewer({ path: "/w/n.rs", preview: true })).toMatchObject({ ok: false });
  });

  it("refuses a Space of another machine", () => {
    expect(run("open", { path: "/w/a.rs" }, { space: "Pi" }).reply).toMatchObject({ ok: false, message: expect.stringMatching(/another machine/) });
  });
});
