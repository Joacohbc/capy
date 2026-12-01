import { describe, expect, it } from "vitest";
import { LIGHT_BASE, themeToCss } from "@/lib/vscode-theme.js";

describe("themeToCss", () => {
  it("maps terminal ANSI and git colors but leaves the chrome to capy", () => {
    const { vars, light } = themeToCss({
      type: "dark",
      colors: {
        "editor.background": "#101010", "panel.background": "#202020", "terminal.background": "#303030",
        "terminal.ansiRed": "#ff0000", "terminal.ansiBrightRed": "#ff8888", focusBorder: "#00ff0080",
        "gitDecoration.addedResourceForeground": "#00ff00",
      },
    });
    expect(light).toBe(false);
    expect(vars["--term-ansi-1"]).toBe("#ff0000");
    expect(vars["--term-ansi-9"]).toBe("#ff8888");
    expect(vars["--git-added"]).toBe("#00ff00");
    for (const chrome of ["--bg", "--bg-panel", "--accent", "--fg", "--border", "--term-bg"]) expect(vars[chrome]).toBeUndefined();
  });

  it("skips invalid colors and seeds light terminal colors", () => {
    const { vars, light } = themeToCss({ type: "light", colors: { "terminal.foreground": "red", "terminal.ansiBlue": "#123" } });
    expect(light).toBe(true);
    expect(vars["--term-fg"]).toBe(LIGHT_BASE["--term-fg"]);
    expect(vars["--term-ansi-4"]).toBe("#123");
  });
});
