import { describe, expect, it } from "vitest";
import { autoDir, clampBox, docked, findPanel, neighbor, panel, panels, rects, remove, replacePanel, resize, sanitize, split, swap } from "@/layout/model.js";

function threeWay() {
  // [ A | [ B / C ] ]
  const a = panel("terminal");
  const b = panel("terminal");
  const c = panel("terminal");
  let tree = split(a, a.id, b, "row");
  tree = split(tree, b.id, c, "column");
  return { tree, a, b, c };
}

describe("split and remove", () => {
  it("auto-tiles along the longest side", () => {
    expect(autoDir({ w: 1400, h: 800 })).toBe("row");
    expect(autoDir({ w: 700, h: 800 })).toBe("column");
  });

  it("splits the target and keeps order", () => {
    const { tree, a, b, c } = threeWay();
    expect(panels(tree).map((p) => p.id)).toEqual([a.id, b.id, c.id]);
    expect(tree.dir).toBe("row");
    expect(tree.b.dir).toBe("column");
  });

  it("removing a panel promotes its sibling", () => {
    const { tree, a, b, c } = threeWay();
    const next = remove(tree, b.id);
    expect(next.dir).toBe("row");
    expect(next.b.id).toBe(c.id);
    expect(remove(remove(next, a.id), c.id)).toBeNull();
  });
});

describe("geometry", () => {
  it("computes rects that tile the box", () => {
    const { tree, a, b, c } = threeWay();
    const r = rects(tree);
    expect(r.get(a.id)).toEqual({ x: 0, y: 0, w: 0.5, h: 1 });
    expect(r.get(b.id)).toEqual({ x: 0.5, y: 0, w: 0.5, h: 0.5 });
    expect(r.get(c.id)).toEqual({ x: 0.5, y: 0.5, w: 0.5, h: 0.5 });
  });

  it("finds neighbors in each direction", () => {
    const { tree, a, b, c } = threeWay();
    expect(neighbor(tree, a.id, "right")).toBe(b.id);
    expect(neighbor(tree, b.id, "down")).toBe(c.id);
    expect(neighbor(tree, c.id, "left")).toBe(a.id);
    expect(neighbor(tree, a.id, "left")).toBeNull();
  });
});

describe("swap and resize", () => {
  it("swaps two panels keeping the shape", () => {
    const { tree, a, c } = threeWay();
    const next = swap(tree, a.id, c.id);
    expect(next.a.id).toBe(c.id);
    expect(next.b.b.id).toBe(a.id);
  });

  it("moves the nearest matching border in the arrow direction and clamps", () => {
    const { tree, a, b, c } = threeWay();
    expect(resize(tree, a.id, "right", 0.1).ratio).toBeCloseTo(0.6);
    expect(resize(tree, a.id, "left", 0.1).ratio).toBeCloseTo(0.4);
    expect(resize(tree, b.id, "left", 0.1).ratio).toBeCloseTo(0.4);
    expect(resize(tree, b.id, "down", 0.2).b.ratio).toBeCloseTo(0.7);
    expect(resize(tree, c.id, "up", 0.2).b.ratio).toBeCloseTo(0.3);
    expect(resize(tree, a.id, "right", 5).ratio).toBe(0.9);
  });

  it("ignores directions without a matching split", () => {
    const { tree, a } = threeWay();
    expect(resize(tree, a.id, "down", 0.1)).toEqual(tree);
  });
});

describe("sanitize", () => {
  it("drops broken nodes and clamps ratios", () => {
    const good = panel("terminal");
    const dirty = { type: "split", dir: "row", ratio: 7, a: good, b: { type: "bogus" } };
    expect(sanitize(dirty)).toEqual(good);
    const clamped = sanitize({ type: "split", id: "s", dir: "column", ratio: 7, a: good, b: panel("terminal") });
    expect(clamped.ratio).toBe(0.9);
    expect(sanitize(null)).toBeNull();
    expect(findPanel(clamped, good.id)).toEqual(good);
  });
});

describe("replacePanel", () => {
  it("swaps a panel in place keeping the split", () => {
    const { tree, b } = threeWay();
    const editor = panel("editor", { path: "/x" });
    const next = replacePanel(tree, b.id, editor);
    expect(next.b.a).toBe(editor);
    expect(findPanel(next, b.id)).toBeNull();
  });
});

describe("floating panels", () => {
  it("lays out the tree without floating panels and clamps boxes inside the area", () => {
    const a = panel("terminal");
    const b = panel("terminal");
    const tree = split(a, a.id, b, "row");
    expect(panels(docked(tree, { [b.id]: { x: 0, y: 0, w: 1, h: 1 } }))).toEqual([a]);
    expect(docked(tree, {})).toBe(tree);
    expect(clampBox({ x: 0.9, y: -0.2, w: 0.5, h: 0.01 })).toEqual({ x: 0.5, y: 0, w: 0.5, h: 0.12 });
  });
});
