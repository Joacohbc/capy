import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { CommandRegistry } from "@/commands/registry.js";
import { TABLE_RESIZE_COMMAND, TABLE_RESIZE_PANEL_KINDS, tableResizePanel } from "@/commands/tableResize.js";
import { DEFAULT_BINDINGS, Keymap } from "@/keymap/keymap.js";

describe("table resize command", () => {
  it("is in the palette registry for note and markdown panels with no default shortcut", () => {
    const registry = new CommandRegistry();
    let runs = 0;
    registry.register(TABLE_RESIZE_COMMAND, "Tabla: redimensionar columna", () => { runs += 1; });
    const command = registry.list().find((entry) => entry.id === TABLE_RESIZE_COMMAND);
    expect(command).toBeTruthy();
    expect(TABLE_RESIZE_PANEL_KINDS).toEqual(["note", "markdown"]);
    expect(DEFAULT_BINDINGS.some((binding) => binding.command === TABLE_RESIZE_COMMAND)).toBe(false);
    const keymap = new Keymap();
    expect(keymap.chordFor(TABLE_RESIZE_COMMAND)).toBeNull();
    expect(registry.run(TABLE_RESIZE_COMMAND)).toBe(true);
    expect(runs).toBe(1);
  });

  it("registers the command in App.svelte with its palette title and context", () => {
    const app = readFileSync(join(import.meta.dirname, "..", "App.svelte"), "utf8");
    expect(app).toContain('commands.register("table.resizeColumn", t("Tabla: redimensionar columna")');
    expect(app).toContain("tableResizePanel(tab.tree, tab.focus)");
    expect(app).toContain("focusColumnResize");
  });

  it("only resolves note and markdown panels as its context", () => {
    const note = { type: "panel", id: "n1", kind: "note", state: {} };
    const markdown = { type: "panel", id: "m1", kind: "markdown", state: {} };
    const editor = { type: "panel", id: "e1", kind: "editor", state: {} };
    const tree = {
      type: "split",
      id: "s1",
      dir: "row",
      ratio: 0.5,
      a: note,
      b: { type: "split", id: "s2", dir: "column", ratio: 0.5, a: markdown, b: editor },
    };
    expect(tableResizePanel(tree, "n1")).toBe(note);
    expect(tableResizePanel(tree, "m1")).toBe(markdown);
    expect(tableResizePanel(tree, "e1")).toBeNull();
    expect(tableResizePanel(tree, "missing")).toBeNull();
  });
});
