// @vitest-environment happy-dom
import { describe, expect, it, vi } from "vitest";
import { ICONS, KIT_GLYPHS } from "@/icons/catalog.js";
import { appIcon, glyph, icon } from "@/plugins/kit.js";

const GLYPHS = ["cpu", "gauge", "clock", "calendar", "share", "globe", "panel", "chevronDown", "chevronRight", "play", "refresh"];

describe("plugin kit icons", () => {
  it("exposes the fixed list of plugin glyphs and points each at the catalog", () => {
    expect(Object.keys(KIT_GLYPHS).sort()).toEqual([...GLYPHS].sort());
    for (const [name, target] of Object.entries(KIT_GLYPHS)) expect(ICONS[target], `${name} -> ${target}`).toBeTruthy();
    expect(KIT_GLYPHS.panel).toBe("split");
  });

  it("draws every glyph from the catalog", () => {
    for (const name of GLYPHS) {
      const svg = glyph(name, 16);
      expect(svg.tagName.toLowerCase(), name).toBe("svg");
      const path = svg.querySelector("path");
      expect(path, name).not.toBeNull();
      expect(path.getAttribute("d"), name).toBe(ICONS[KIT_GLYPHS[name]].d);
      expect(ICONS[KIT_GLYPHS[name]].d.length, name).toBeGreaterThan(0);
    }
  });

  it("makes panel an alias of split", () => {
    expect(glyph("panel").querySelector("path").getAttribute("d")).toBe(ICONS.split.d);
  });

  it("does not throw on an unknown glyph", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    try {
      expect(() => glyph("nope")).not.toThrow();
      expect(warn.mock.calls.flat().join(" ")).toContain("nope");
    } finally {
      warn.mockRestore();
    }
  });

  it("keeps returning /icons/<name>.svg for Material icons", () => {
    const img = icon("docker");
    expect(img.getAttribute("src")).toBe("/icons/docker.svg");
    expect(appIcon(null, "console").getAttribute("src")).toBe("/icons/console.svg");
  });
});
