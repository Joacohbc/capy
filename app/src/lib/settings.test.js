import { describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS, excludeMatcher, matchesQuery, parseSettings, settingsSchema, stripComments } from "@/lib/settings.js";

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

  it("sizes pets 0.5–3×, 1 by default, ignoring other values", () => {
    expect(DEFAULT_SETTINGS["pets.size"]).toBe(1);
    expect(parseSettings('{"pets.size": 2}')["pets.size"]).toBe(2);
    expect(parseSettings('{"pets.size": 9}')["pets.size"]).toBe(1);
    expect(parseSettings('{"pets.size": "2"}')["pets.size"]).toBe(1);
    expect(DEFAULT_SETTINGS["git.scanDepth"]).toBe(3);
    expect(parseSettings('{"git.scanDepth": 5}')["git.scanDepth"]).toBe(5);
    expect(parseSettings('{"git.scanDepth": 0}')["git.scanDepth"]).toBe(3);
    expect(parseSettings('{"git.scanDepth": 20}')["git.scanDepth"]).toBe(3);
    expect(parseSettings('{"git.scanDepth": "3"}')["git.scanDepth"]).toBe(3);
  });

  it("reads capy-web remote access only from known modes; Cloudflare's config is not a setting", () => {
    expect(parseSettings('{"memory.docs": "repo", "memory.docsFolder": "docs/dev"}')).toMatchObject({ "memory.docs": "repo", "memory.docsFolder": "docs/dev" });
    for (const folder of ["/etc", "../x", ".git", "a/../b", " "]) expect(parseSettings(JSON.stringify({ "memory.docsFolder": folder }))["memory.docsFolder"], folder).toBe(null);
    expect(DEFAULT_SETTINGS["web.access"]).toBe(null);
    expect(parseSettings('{"web.access": "cloudflare"}')["web.access"]).toBe("cloudflare");
    expect(parseSettings('{"web.access": "funnel"}')["web.access"]).toBe(null);
    expect(parseSettings('{"web.access": 3}')["web.access"]).toBe(null);
    // The tunnel, its hostname and the allowed emails live in the system keyring (D47).
    expect(Object.keys(DEFAULT_SETTINGS).some((k) => k.startsWith("web.cloudflare."))).toBe(false);
    expect(settingsSchema().some((s) => s.key.startsWith("web.cloudflare."))).toBe(false);
  });

  it("keeps pets off by default and accepts only booleans", () => {
    expect(DEFAULT_SETTINGS["pets.enabled"]).toBe(false);
    expect(parseSettings('{"pets.enabled": "yes"}')["pets.enabled"]).toBe(false);
    expect(parseSettings('{"pets.enabled": true}')["pets.enabled"]).toBe(true);
    expect(DEFAULT_SETTINGS["terminal.restoreScrollback"]).toBe(true);
    expect(parseSettings('{"terminal.restoreScrollback": "no"}')["terminal.restoreScrollback"]).toBe(true);
    expect(parseSettings('{"terminal.restoreScrollback": false}')["terminal.restoreScrollback"]).toBe(false);
  });

  it("turns editor decorations on by default and lets each one be turned off", () => {
    for (const key of ["editor.gitGutter", "editor.bracketColors", "editor.indentColors"]) {
      expect(DEFAULT_SETTINGS[key]).toBe(true);
      expect(parseSettings(`{"${key}": false}`)[key]).toBe(false);
      expect(parseSettings(`{"${key}": "off"}`)[key]).toBe(true);
    }
  });

  it("validates markdown table cells as wrap or truncate, wrap by default", () => {
    expect(DEFAULT_SETTINGS["markdown.tableCells"]).toBe("wrap");
    expect(parseSettings('{"markdown.tableCells": "truncate"}')["markdown.tableCells"]).toBe("truncate");
    expect(parseSettings('{"markdown.tableCells": "wrap"}')["markdown.tableCells"]).toBe("wrap");
    expect(parseSettings('{"markdown.tableCells": "ellipsis"}')["markdown.tableCells"]).toBe("wrap");
    expect(parseSettings('{"markdown.tableCells": true}')["markdown.tableCells"]).toBe("wrap");
    expect(parseSettings('{"markdown.tableCells": null}')["markdown.tableCells"]).toBe("wrap");
    const item = settingsSchema().find((entry) => entry.key === "markdown.tableCells");
    expect(item.type).toBe("choice");
    expect(item.options.map((opt) => opt.value)).toEqual(["wrap", "truncate"]);
  });

  it("keeps comment markers inside strings", () => {
    expect(JSON.parse(stripComments('{"a": "x // y /* z */"}')).a).toBe("x // y /* z */");
    expect(parseSettings('{"ui.appIcon": "peek"}')["ui.appIcon"]).toBeNull();
    expect(parseSettings('{"ui.appIcon": "onsen"}')["ui.appIcon"]).toBe("onsen");
    expect(parseSettings(null)).toEqual(DEFAULT_SETTINGS);
  });

  it("parses explorer settings and matches exclude patterns", () => {
    const s = parseSettings('{"explorer.showHidden": false, "explorer.exclude": ["node_modules", "*.pyc", 3], "ui.fontFamily": "Inter"}');
    expect(s["explorer.showHidden"]).toBe(false);
    expect(s["explorer.exclude"]).toEqual(["node_modules", "*.pyc"]);
    expect(s["ui.fontFamily"]).toBe("Inter");
    const hide = excludeMatcher(s["explorer.exclude"]);
    expect([hide("node_modules"), hide("a.pyc"), hide("a.py"), hide("node_modules2")]).toEqual([true, true, false, false]);
  });

  it("describes every default setting exactly once and filters by query", () => {
    expect(settingsSchema().map((s) => s.key).sort()).toEqual(Object.keys(DEFAULT_SETTINGS).sort());
    const hits = settingsSchema().filter((s) => matchesQuery(s, "fuente")).map((s) => s.key);
    expect(hits).toContain("terminal.fontFamily");
    expect(hits).not.toContain("editor.vim");
  });
});
