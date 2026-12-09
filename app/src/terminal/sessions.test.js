import { describe, expect, it } from "vitest";
import { closeAllSummary, detachedAgents, detachedSessions, sessionName, stillDetached } from "@/terminal/sessions.js";

const term = (id, sessionId) => ({ type: "panel", id, kind: "terminal", state: { cwd: "/w", sessionId } });
const ws = {
  spaces: [
    { id: "a", name: "here", tabs: [{ id: "t1", tree: { type: "split", id: "s1", dir: "row", ratio: 0.5, a: term("p1", 1), b: term("p2", null) } }] },
    { id: "b", name: "pi", host: "pi", tabs: [{ id: "t2", tree: term("p3", 1) }] },
  ],
};
const s = (id, extra = {}) => ({ id, alive: true, argv: ["/bin/zsh"], started_unix: id, ...extra });

describe("detachedSessions", () => {
  it("lists live sessions of the host without a panel, agents first then newest", () => {
    const list = detachedSessions([s(1), s(2), s(3, { agent: "agy" }), s(4, { alive: false }), s(5)], ws, null);
    expect(list.map((x) => x.id)).toEqual([3, 5, 2]);
  });

  it("matches panels per host: the same id on another machine is another session", () => {
    expect(detachedSessions([s(1), s(2)], ws, "pi").map((x) => x.id)).toEqual([2]);
  });
});

describe("closeAllSummary", () => {
  it("counts terminals and the agents among them", () => {
    expect(closeAllSummary([])).toEqual({ count: 0, agents: 0 });
    expect(closeAllSummary([s(1), s(2)])).toEqual({ count: 2, agents: 0 });
    expect(closeAllSummary([s(1, { agent: "claude" }), s(2), s(3, { agent: "codex" })])).toEqual({ count: 3, agents: 2 });
  });
});

describe("stillDetached", () => {
  it("closes only confirmed sessions that are still detached", () => {
    const now = [s(2), s(3), s(5, { alive: false }), s(6)];
    expect(stillDetached([2, 5, 6], now, ws, null).map((x) => x.id)).toEqual([6, 2]);
  });

  it("spares a confirmed session that got a panel meanwhile", () => {
    expect(stillDetached([1, 2], [s(1), s(2)], ws, null).map((x) => x.id)).toEqual([2]);
  });

  it("never closes a session detached after the dialog opened", () => {
    expect(stillDetached([], [s(2), s(3)], ws, null)).toEqual([]);
  });
});

describe("sessionName", () => {
  it("prefers the agent, then the title, then the program", () => {
    expect(sessionName(s(1, { agent: "claude", title: "x" }))).toBe("claude");
    expect(sessionName(s(1, { title: "vim a.txt" }))).toBe("vim a.txt");
    expect(sessionName(s(1))).toBe("zsh");
  });
});

describe("detachedAgents", () => {
  it("offers agents whose terminal has no panel here, in a Space of their machine", () => {
    const states = { "local:1": { agent: "claude", state: "working" }, "local:7": { agent: "agy", state: "waiting" }, "local:8": { state: "idle" }, "pi:9": { agent: "codex", state: "idle" }, "gone:3": { agent: "x", state: "idle" } };
    const spaceFor = (host) => ws.spaces.find((sp) => (sp.host ?? null) === host) ?? null;
    expect(detachedAgents(states, ws, spaceFor)).toEqual([
      { key: "local:7", sessionId: 7, host: null, spaceId: "a", agent: "agy", state: "waiting", detached: true },
      { key: "pi:9", sessionId: 9, host: "pi", spaceId: "b", agent: "codex", state: "idle", detached: true },
    ]);
  });
});
