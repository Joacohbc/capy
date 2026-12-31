// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { LAYERS, rectFor } from "@/boards/place.js";

const notes = import.meta.glob("../../../../capynote/packages/editor/src/**/*.{svelte,css}", { query: "?raw", import: "default", eager: true });
const styles = { ...notes, ...import.meta.glob("@/**/*.{svelte,css}", { query: "?raw", import: "default", eager: true }), ...import.meta.glob("@plugins/**/*.{css,js}", { query: "?raw", import: "default", eager: true }) };
/** Fixed, but not over the panels: the page itself and the edges of the window. */
const UNDER = new Set(["html.web-touch #app", ".edge"]);

function add(className, [left, top, width, height], parent = document.body) {
  const el = parent.appendChild(document.createElement("div"));
  el.className = className;
  el.getBoundingClientRect = () => ({ left, top, width, height, right: left + width, bottom: top + height });
  return el;
}

afterEach(() => {
  document.body.replaceChildren();
  document.body.className = "";
});

describe("the place of a board", () => {
  it("is its gap", () => {
    expect(rectFor(add("gap", [10, 20, 300, 200]))).toEqual({ x: 10, y: 20, width: 300, height: 200 });
    expect(rectFor(add("gap", [10, 20, 0, 200]))).toBeNull();
  });

  it("is given up to what touches it, not to what is beside it", () => {
    const gap = add("gap", [100, 100, 200, 200]);
    const menu = add("menu", [0, 0, 100, 100]);
    expect(rectFor(gap)).not.toBeNull();
    menu.getBoundingClientRect = () => ({ left: 0, top: 0, right: 101, bottom: 101 });
    expect(rectFor(gap)).toBeNull();
  });

  it("is kept inside the floating panel that holds it", () => {
    const slot = add("slot floating", [0, 0, 500, 500]);
    const gap = add("gap", [100, 100, 200, 200], slot);
    expect(rectFor(gap)).not.toBeNull();
    add("slot floating", [150, 150, 50, 50]);
    expect(rectFor(gap)).toBeNull();
  });

  it("leaves free the corner that resizes a floating panel", () => {
    const of = (path) => Object.entries(styles).find(([file]) => file.endsWith(path))[1];
    const [, grip] = of("layout/LayoutView.svelte").match(/\n  \.grip \{[^}]*height: (\d+)px/);
    expect(of("boards/BoardPanel.svelte")).toContain(`:global(.slot.floating) .gap { margin-bottom: ${grip}px; }`);
  });

  it("is hidden while something is dragged", () => {
    const gap = add("gap", [100, 100, 200, 200]);
    for (const className of ["dragging", "x dragging-panel"]) {
      document.body.className = className;
      expect(rectFor(gap), className).toBeNull();
    }
  });

  it("knows every layer that is fixed over the window", () => {
    const known = LAYERS.split(", ");
    const missing = Object.entries(styles).flatMap(([file, source]) =>
      [...source.matchAll(/([^{}]+)\{[^{}]*position:\s*fixed/g)]
        .map(([, selector]) => selector.replace(/\/\*[\s\S]*?\*\//g, "").split(/<style[^>]*>/).at(-1).trim())
        .filter((selector) => !UNDER.has(selector) && !selector.split(",").every((one) => known.some((layer) => one.trim().split(/\s+/).includes(layer))))
        .map((selector) => `${file}: ${selector}`));
    expect(Object.keys(styles).length).toBeGreaterThan(50);
    expect(missing).toEqual([]);
    expect(known).toContain(".cm-tooltip");
  });
});
