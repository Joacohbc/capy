import { describe, expect, it } from "vitest";
import { LIGHT_BASE, themeToCss } from "./vscode-theme.js";

describe("themeToCss", () => {
  it("maps editor, sidebar and terminal ANSI colors with fallbacks", () => {
    const { vars, light } = themeToCss({
      type: "dark",
      colors: { "editor.background": "#101010", "panel.background": "#202020", "terminal.ansiRed": "#ff0000", "terminal.ansiBrightRed": "#ff8888", focusBorder: "#00ff0080" },
    });
    expect(light).toBe(false);
    expect(vars["--bg"]).toBe("#101010");
    expect(vars["--bg-panel"]).toBe("#202020");
    expect(vars["--term-bg"]).toBe("#202020");
    expect(vars["--term-ansi-1"]).toBe("#ff0000");
    expect(vars["--term-ansi-9"]).toBe("#ff8888");
    expect(vars["--accent"]).toBe("#00ff0080");
    expect(vars["--fg"]).toBeUndefined();
  });

  it("skips invalid colors and seeds light themes", () => {
    const { vars, light } = themeToCss({ type: "light", colors: { "editor.background": "red", "editor.foreground": "#123" } });
    expect(light).toBe(true);
    expect(vars["--bg"]).toBe(LIGHT_BASE["--bg"]);
    expect(vars["--fg"]).toBe("#123");
  });
});
