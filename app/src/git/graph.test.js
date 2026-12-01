import { describe, expect, it } from "vitest";
import { layoutGraph } from "@/git/graph.js";

const c = (hash, ...parents) => ({ hash, parents });

describe("layoutGraph", () => {
  it("keeps a linear history in one lane without a line above the tip", () => {
    const rows = layoutGraph([c("c", "b"), c("b", "a"), c("a")]);
    expect(rows.map((r) => r.col)).toEqual([0, 0, 0]);
    expect(rows[0].top).toEqual([]);
    expect(rows[1].top).toEqual([[0, 0]]);
    expect(rows[2].bottom).toEqual([]);
  });

  it("opens a lane for a merge parent and joins it back at the fork point", () => {
    // m merges f into main; f and b both descend from a.
    const rows = layoutGraph([c("m", "b", "f"), c("f", "a"), c("b", "a"), c("a")]);
    expect(rows[0].bottom).toEqual([[0, 0], [0, 1]]);
    expect(rows[1].col).toBe(1);
    expect(rows[2].col).toBe(0);
    expect(rows[2].top).toEqual([[0, 0], [1, 1]]);
    expect(rows[3].col).toBe(0);
    expect(rows[3].top).toEqual([[0, 0], [1, 0]]);
    expect(rows[3].width).toBe(2);
  });

  it("places unrelated tips in free lanes", () => {
    const rows = layoutGraph([c("x", "a"), c("y", "a"), c("a")]);
    expect(rows.map((r) => r.col)).toEqual([0, 1, 0]);
    expect(rows[2].top).toEqual([[0, 0], [1, 0]]);
  });
});
