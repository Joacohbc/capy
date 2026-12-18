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

  it("reads capy-web remote access only from known modes and valid Cloudflare names", () => {
    expect([DEFAULT_SETTINGS["web.access"], DEFAULT_SETTINGS["web.cloudflare.tunnel"], DEFAULT_SETTINGS["web.cloudflare.hostname"]]).toEqual([null, null, null]);
    const ok = parseSettings('{"web.access": "cloudflare", "web.cloudflare.tunnel": "capy", "web.cloudflare.hostname": "capy.example.com"}');
    expect([ok["web.access"], ok["web.cloudflare.tunnel"], ok["web.cloudflare.hostname"]]).toEqual(["cloudflare", "capy", "capy.example.com"]);
    const bad = parseSettings('{"web.access": "funnel", "web.cloudflare.tunnel": "--url", "web.cloudflare.hostname": "https://x.com"}');
    expect([bad["web.access"], bad["web.cloudflare.tunnel"], bad["web.cloudflare.hostname"]]).toEqual([null, null, null]);
    expect(parseSettings('{"web.access": 3}')["web.access"]).toBe(null);
    const field = (key) => settingsSchema().find((s) => s.key === key);
    expect(field("web.cloudflare.hostname").validate("https://x.com")).toBe(false);
    expect(field("web.cloudflare.tunnel").validate("capy")).toBe(true);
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
