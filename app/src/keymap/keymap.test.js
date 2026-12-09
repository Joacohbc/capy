import { describe, expect, it } from "vitest";
import { chordFromEvent, chordLabel, Keymap, normalizeChord, parseKeysJson, BROWSER_RESERVED } from "@/keymap/keymap.js";

const ev = (code, mods = {}) => ({ code, ctrlKey: false, altKey: false, shiftKey: false, ...mods });

describe("chords", () => {
  it("uses physical keys so layouts do not matter", () => {
    expect(chordFromEvent(ev("Backslash", { altKey: true }))).toBe("alt+\\");
    expect(chordFromEvent(ev("KeyP", { ctrlKey: true, shiftKey: true }))).toBe("ctrl+shift+p");
    expect(chordFromEvent(ev("Digit3", { ctrlKey: true }))).toBe("ctrl+3");
    expect(chordFromEvent(ev("ArrowLeft", { altKey: true, shiftKey: true }))).toBe("alt+shift+left");
    expect(chordFromEvent(ev("ShiftLeft", { shiftKey: true }))).toBeNull();
  });

  it("normalizes user-written chords", () => {
    expect(normalizeChord("Shift+Alt+ArrowLeft")).toBe("alt+shift+left");
    expect(normalizeChord("Control+P")).toBe("ctrl+p");
    expect(chordLabel("ctrl+shift+p")).toBe("Ctrl+Shift+P");
  });
});

describe("Keymap", () => {
  const km = new Keymap();

  it("resolves default bindings", () => {
    expect(km.resolve("alt+left")).toBe("pane.focus.left");
    expect(km.resolve("ctrl+shift+p")).toBe("palette.open");
  });

  it("leaves Alt+Enter to the terminal so agents like Claude Code can insert a newline", () => {
    expect(km.resolve("alt+enter", { terminalFocus: true })).toBeNull();
    expect(km.resolve(chordFromEvent(ev("KeyN", { altKey: true })))).toBe("pane.newTerminal");
    expect(km.resolve(chordFromEvent(ev("Backquote", { ctrlKey: true })))).toBe("pane.newTerminal");
  });

  it("opens files with Ctrl+P everywhere, like VS Code", () => {
    expect(km.resolve("ctrl+p", { terminalFocus: true })).toBe("palette.files");
    expect(km.resolve("ctrl+p", { terminalFocus: false })).toBe("palette.files");
  });

  it("supports negated contexts", () => {
    const custom = new Keymap([{ key: "ctrl+k", command: "x", when: "!terminalFocus" }]);
    expect(custom.resolve("ctrl+k", { terminalFocus: true })).toBeNull();
    expect(custom.resolve("ctrl+k", {})).toBe("x");
  });

  it("resize mode captures arrows and suspends normal bindings", () => {
    expect(km.resolve("left", { resizeMode: true })).toBe("pane.resize.left");
    expect(km.resolve("left", {})).toBeNull();
    expect(km.resolve("alt+left", { resizeMode: true })).toBeNull();
  });

  it("passthrough sends everything to the terminal except its own toggle", () => {
    const ctx = { terminalFocus: true, passthrough: true };
    expect(km.resolve("alt+left", ctx)).toBeNull();
    expect(km.resolve("ctrl+alt+shift+k", ctx)).toBe("terminal.togglePassthrough");
  });

  it("user overrides replace and unbind", () => {
    const custom = new Keymap(undefined, [
      { key: "alt+z", command: "pane.zoom" },
      { key: "ctrl+w", command: "-" },
    ]);
    expect(custom.resolve("alt+z")).toBe("pane.zoom");
    expect(custom.resolve("ctrl+w")).toBeNull();
    expect(custom.chordFor("pane.zoom")).toBe("alt+\\");
  });

  it("parses every keys.json shape", () => {
    expect(parseKeysJson({ "alt+z": "pane.zoom" })).toEqual([{ key: "alt+z", command: "pane.zoom" }]);
    expect(parseKeysJson({ bindings: [{ key: "a", command: "b" }] })).toHaveLength(1);
    expect(parseKeysJson(null)).toEqual([]);
  });

  it("has no conflicts by default", () => {
    expect(km.conflicts()).toEqual([]);
  });
});

describe("chords a browser keeps", () => {
  it("are left unbound in capy-web, so the palette shows no chord that cannot work", () => {
    const web = new Keymap(undefined, [{ key: "ctrl+w", command: "pane.close" }], BROWSER_RESERVED);
    expect(web.resolve("ctrl+w")).toBeNull();
    expect(web.chordFor("tab.close")).toBeNull();
    expect(web.chordFor("tab.new")).toBeNull();
    expect(web.chordFor("space.next")).toBeNull();
    expect(web.resolve("ctrl+3")).toBeNull();
    expect(web.resolve("ctrl+shift+p")).toBe("palette.open");
    expect(new Keymap().chordFor("tab.close")).toBe("ctrl+w");
  });
});
