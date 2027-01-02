import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it, vi } from "vitest";

vi.mock("@/icons/icons.js", () => ({
  iconUrl: (name) => `/icons/${name}.svg`,
  loadIcons: async () => {},
  setLightIcons: () => {},
}));

import { ICONS } from "@/icons/catalog.js";
import { mostUrgent } from "@/agents/agents.js";
import { panelIcon, tabIcon } from "@/layout/panelIcon.js";

const panel = (kind, state = {}, id = `${kind}-1`) => ({ type: "panel", id, kind, state });
const split = (a, b) => ({ type: "split", id: "s1", dir: "row", ratio: 0.5, a, b });
const tab = (tree, focus) => ({ id: "t1", title: null, tree, focus });
const agent = (icon, state = "working", name = "claude") => ({ agent: name, name, state, icon });

describe("panelIcon", () => {
  it("uses the terminal icon, or the logo of its agent", () => {
    expect(panelIcon(panel("terminal"), { agent: null, iconsReady: true })).toEqual({ name: "terminal", tone: null });
    expect(panelIcon(panel("terminal"), { agent: agent("/icons/claude.svg"), iconsReady: true })).toEqual({ url: "/icons/claude.svg" });
  });

  it("uses the catalog icons of settings and browser", () => {
    expect(panelIcon(panel("settings"), { agent: null, iconsReady: true })).toEqual({ name: "settings", tone: null });
    expect(panelIcon(panel("browser"), { agent: null, iconsReady: true })).toEqual({ name: "globe", tone: null });
  });

  it("gives chat, question and board their own icon and color", () => {
    expect(panelIcon(panel("chat"), { agent: null, iconsReady: true })).toEqual({ name: "chat", tone: "--kind-chat" });
    expect(panelIcon(panel("question"), { agent: null, iconsReady: true })).toEqual({ name: "question", tone: "--kind-question" });
    expect(panelIcon(panel("board"), { agent: null, iconsReady: true })).toEqual({ name: "board", tone: "--kind-board" });
    // The question's header shows the agent logo separately: its own icon does not change.
    expect(panelIcon(panel("question", { agent: "claude" }), { agent: agent("/icons/claude.svg"), iconsReady: true })).toEqual({
      name: "question",
      tone: "--kind-question",
    });
  });

  it("marks a multi-file diff as compare and keeps the file icon of a diff with a path", () => {
    expect(panelIcon(panel("diff", { multi: true }), { agent: null, iconsReady: true })).toEqual({ name: "compare", tone: null });
    expect(panelIcon(panel("diff", { path: "src/lib/a.ts" }), { agent: null, iconsReady: true })).toEqual({ url: "/icons/a.ts.svg" });
    expect(panelIcon(panel("diff", { multi: true, path: "src/lib/a.ts" }), { agent: null, iconsReady: true })).toEqual({
      url: "/icons/a.ts.svg",
    });
  });

  it("uses the note icon without a path and the Material icon of a file, only once icons are ready", () => {
    const ready = { agent: null, iconsReady: true };
    expect(panelIcon(panel("note", { path: "" }), ready)).toEqual({ url: "/icons/sin-titulo.carpi.svg" });
    expect(panelIcon(panel("note", { path: "/repo/plan.carpi" }), ready)).toEqual({ url: "/icons/plan.carpi.svg" });
    expect(panelIcon(panel("editor", { path: "/repo/main.ts" }), ready)).toEqual({ url: "/icons/main.ts.svg" });
    const notReady = { agent: null, iconsReady: false };
    expect(panelIcon(panel("note", { path: "" }), notReady)).toBeNull();
    expect(panelIcon(panel("note", { path: "/repo/plan.carpi" }), notReady)).toBeNull();
    expect(panelIcon(panel("editor", { path: "/repo/main.ts" }), notReady)).toBeNull();
  });
});

describe("tabIcon", () => {
  const opts = (agents, iconsReady = true) => ({ agentOf: (p) => agents[p.id] ?? null, iconsReady });

  it("shows the chat of a focused chat beside an agent terminal", () => {
    const chat = panel("chat", {}, "chat");
    const term = panel("terminal", { sessionId: 1 }, "term");
    const tree = split(chat, term);
    const out = tabIcon(tab(tree, "chat"), opts({ term: agent("/icons/claude.svg") }));
    expect(out).toEqual({ name: "chat", tone: "--kind-chat" });
  });

  it("shows the agent logo when the focused panel is a file beside an agent", () => {
    const file = panel("editor", { path: "/repo/a.ts" }, "file");
    const term = panel("terminal", { sessionId: 1 }, "term");
    const tree = split(file, term);
    const out = tabIcon(tab(tree, "file"), opts({ term: agent("/icons/claude.svg") }));
    expect(out).toEqual({ url: "/icons/claude.svg" });
  });

  it("shows the agent of the most urgent state when there are two", () => {
    const first = panel("terminal", { sessionId: 1 }, "a");
    const second = panel("terminal", { sessionId: 2 }, "b");
    const tree = split(first, second);
    const agents = {
      a: agent("/icons/a.svg", "working", "claude"),
      b: agent("/icons/b.svg", "waiting", "codex"),
    };
    const urgent = mostUrgent(Object.values(agents).map((a) => a.state));
    const expected = Object.values(agents).find((a) => a.state === urgent).icon;
    const out = tabIcon(tab(tree, "a"), opts(agents));
    expect(out).toEqual({ url: expected });
  });

  it("falls back to the focused panel when the tab has no agent", () => {
    const settings = panel("settings", {}, "settings");
    const browser = panel("browser", {}, "browser");
    const tree = split(settings, browser);
    expect(tabIcon(tab(tree, "settings"), opts({}))).toEqual({ name: "settings", tone: null });
  });

  it("uses the first panel when the focus is not in the tree", () => {
    const settings = panel("settings", {}, "settings");
    const browser = panel("browser", {}, "browser");
    const tree = split(settings, browser);
    expect(tabIcon(tab(tree, "missing"), opts({}))).toEqual({ name: "settings", tone: null });
  });
});

describe("icon pairs and tokens", () => {
  it("does not repeat a name and tone pair among chat, question, board and the other kinds", () => {
    const kinds = [
      panel("terminal"),
      panel("settings"),
      panel("browser"),
      panel("chat"),
      panel("question"),
      panel("board"),
      panel("skills"),
      panel("boards"),
      panel("diff", { multi: true }),
    ];
    const pairs = kinds
      .map((p) => panelIcon(p, { agent: null, iconsReady: true }))
      .filter((icon) => icon && "name" in icon)
      .map((icon) => `${icon.name}\u0000${icon.tone}`);
    expect(pairs).toHaveLength(kinds.length);
    expect(new Set(pairs).size).toBe(pairs.length);
    for (const p of kinds) expect(ICONS).toHaveProperty(panelIcon(p).name);
  });

  it("defines the three color tokens in dark and light with different values", () => {
    const css = readFileSync(join(import.meta.dirname, "..", "theme.css"), "utf8");
    const dark = css.match(/:root\s*\{([^}]*)\}/)?.[1] ?? "";
    const light = css.match(/:root\[data-light="1"\]\s*\{([^}]*)\}/)?.[1] ?? "";
    const value = (block, token) => block.match(new RegExp(`${token}\\s*:\\s*([^;]+);`))?.[1]?.trim() ?? null;
    const tokens = ["--kind-chat", "--kind-question", "--kind-board"];
    const darkValues = [];
    const lightValues = [];
    for (const token of tokens) {
      const d = value(dark, token);
      const l = value(light, token);
      expect(d, `${token} in dark`).toBeTruthy();
      expect(l, `${token} in light`).toBeTruthy();
      expect(d, `${token} differs between dark and light`).not.toBe(l);
      darkValues.push(d);
      lightValues.push(l);
    }
    expect(new Set(darkValues).size).toBe(tokens.length);
    expect(new Set(lightValues).size).toBe(tokens.length);
  });
});
