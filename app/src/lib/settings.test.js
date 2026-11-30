import { describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS, parseSettings, stripComments } from "./settings.js";

describe("settings", () => {
  it("parses JSONC and validates ranges and types", () => {
    const s = parseSettings(`{
      // theme
      "theme": "Monokai", /* x */
      "terminal.fontSize": 99,
      "editor.fontSize": 16,
      "editor.vim": "yes",
    }`);
    expect(s.theme).toBe("Monokai");
    expect(s["terminal.fontSize"]).toBe(DEFAULT_SETTINGS["terminal.fontSize"]);
    expect(s["editor.fontSize"]).toBe(16);
    expect(s["editor.vim"]).toBe(false);
  });

  it("keeps comment markers inside strings", () => {
    expect(JSON.parse(stripComments('{"a": "x // y /* z */"}')).a).toBe("x // y /* z */");
    expect(parseSettings(null)).toEqual(DEFAULT_SETTINGS);
  });
});
