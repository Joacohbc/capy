// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { fuzzyMatch, highlight, rank } from "@/palette/fuzzy.js";
import { detectMode, linkEntries, linkIn, orderCommands, parseAliases, runEntries, switchEntries, touch } from "@/palette/sources.js";
import { addSpace, addTab, emptyWorkspace, newTab } from "@/layout/workspace.js";
import Palette from "@/palette/Palette.svelte";

describe("fuzzy", () => {
  it("matches subsequences and prefers word starts", () => {
    expect(fuzzyMatch("pnt", "Panel: nueva terminal")).not.toBeNull();
    expect(fuzzyMatch("xyz", "Panel")).toBeNull();
    const ranked = rank(["Pestaña: nueva", "Panel: nueva terminal"], "nt", (s) => s);
    expect(ranked[0].item).toBe("Panel: nueva terminal");
  });

  it("keeps order on empty query and highlights hits", () => {
    expect(rank(["b", "a"], "", (s) => s).map((r) => r.item)).toEqual(["b", "a"]);
    expect(highlight("abc", [0, 1])).toEqual([{ text: "ab", hit: true }, { text: "c", hit: false }]);
  });
});

describe("modes", () => {
  it("detects prefixes", () => {
    expect(detectMode(">ls")).toEqual({ mode: "run", query: "ls" });
    expect(detectMode("@ main")).toEqual({ mode: "switch", filter: null, query: "main" });
    expect(detectMode("@s")).toEqual({ mode: "switch", filter: "spaces", query: "" });
    expect(detectMode("@s capy")).toEqual({ mode: "switch", filter: "spaces", query: "capy" });
    expect(detectMode("@t")).toEqual({ mode: "switch", filter: "tabs", query: "" });
    expect(detectMode("@t agy")).toEqual({ mode: "switch", filter: "tabs", query: "agy" });
    expect(detectMode("@sistema")).toEqual({ mode: "switch", filter: null, query: "sistema" });
    expect(detectMode("~/x").mode).toBe("files");
    expect(detectMode("zoom").mode).toBe("commands");
  });

  it("recognizes a pasted link in commands mode", () => {
    expect(linkIn(" https://skills.sh/Joacohbc/x ")).toBe("https://skills.sh/Joacohbc/x");
    expect(linkIn("localhost:5173")).toBe("http://localhost:5173/");
    expect(linkIn("zoom in")).toBeNull();
    expect(linkIn("github.com")).toBeNull();
    expect(detectMode("https://a.dev").mode).toBe("commands");
  });

  it("offers a panel and the browser for a page, and only the browser where a panel refuses it", () => {
    const places = (...args) => linkEntries(...args).map((entry) => entry.where);
    expect(places("https://a.b/", true)).toEqual(["panel", "browser"]);
    expect(places("http://192.168.1.5:3000/", true)).toEqual(["browser"]);
    expect(places("https://a.b/", false)).toEqual(["browser"]);
    // What each one does comes first: a long link would hide it.
    expect(linkEntries("https://a.b/", true).map(({ label, detail }) => [label, detail])).toEqual([["Abrir en un panel", "https://a.b/"], ["Abrir en tu navegador…", "https://a.b/"]]);
  });

  it("orders commands by recent use", () => {
    const cmds = [{ id: "a", title: "B" }, { id: "b", title: "A" }, { id: "c", title: "C" }];
    expect(orderCommands(cmds, ["c"]).map((c) => c.id)).toEqual(["c", "b", "a"]);
    expect(touch(["x", "y"], "y", 2)).toEqual(["y", "x"]);
  });

  it("parses command aliases and builds run entries", () => {
    const aliases = parseAliases({ aliases: [{ name: "htop", command: "htop", place: "tab", keepOpen: false }, { name: "bad" }] });
    expect(aliases).toEqual([{ name: "htop", command: "htop", description: "", place: "tab", keepOpen: false }]);
    const { entries, typed } = runEntries(aliases, ["htop", "make"], "cargo test");
    expect(entries.map((e) => e.command)).toEqual(["htop", "make"]);
    expect(typed.command).toBe("cargo test");
  });

  it("lists spaces and tabs with filters", () => {
    let ws = addTab(emptyWorkspace("/h"), newTab("/a"));
    ws = addSpace(ws, "work", "/w");
    const all = switchEntries(ws, () => "t");
    expect(all.filter((e) => e.kind === "space")).toHaveLength(2);
    expect(all.filter((e) => e.kind === "tab")).toHaveLength(3);
    expect(switchEntries(ws, () => "t", "spaces").every((e) => e.kind === "space")).toBe(true);
    expect(switchEntries(ws, () => "t", "tabs").every((e) => e.kind === "tab")).toBe(true);
  });
});

let shown = null;
afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  document.body.replaceChildren();
});

function show(props = {}) {
  const target = document.body.appendChild(document.createElement("div"));
  const ws = props.ws ?? emptyWorkspace("/h");
  shown = mount(Palette, {
    target,
    props: { initial: "", ws, titleOf: (tab) => tab.title ?? "terminal", commands: [], commandMru: [], chordFor: () => null, aliases: [], recentRuns: [], onCommand() {}, onSwitch() {}, onRun() {}, onClose() {}, ...props },
  });
  flushSync();
  return { target, items: () => [...target.querySelectorAll(".item")] };
}

describe("Palette icons", () => {
  it("draws commands, a tab without icon, a Space without badge and a typed command as svg", () => {
    const commands = show({ commands: [{ id: "c1", title: "Abrir" }] });
    const command = commands.items()[0];
    expect(command.querySelector(".icon svg")).not.toBeNull();
    expect(command.textContent).not.toContain("›");

    const switching = show({ initial: "@", switchIcon: (item) => (item.kind === "tab" ? { icon: { name: "terminal", tone: null } } : {}) });
    expect(switching.items()).toHaveLength(2);
    for (const item of switching.items()) expect(item.querySelector(".icon svg"), item.textContent).not.toBeNull();

    const run = show({ initial: ">htop" });
    const typed = run.items()[0];
    expect(typed.textContent).toContain("htop");
    expect(typed.querySelector(".icon svg")).not.toBeNull();
  });

  it("still draws the letter of a picker item passed as icon", () => {
    const { items } = show({ picker: { items: [{ label: "Sin icono", key: "", icon: "A" }], onPick: vi.fn() } });
    const item = items()[0];
    expect(item.textContent).toContain("A");
    expect(item.textContent).not.toContain("•");
  });
});
