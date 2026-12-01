import { describe, expect, it } from "vitest";
import { tags as t } from "@lezer/highlight";
import { highlightSpecs, lookup, scopeTable } from "@/editor/highlight.js";
import { HIBERNATE_AFTER_MS, StateCache } from "@/editor/states.js";

describe("highlight from tokenColors", () => {
  const tokenColors = [
    { scope: "comment", settings: { foreground: "#111111", fontStyle: "italic" } },
    { scope: ["keyword", "storage.type"], settings: { foreground: "#222222" } },
    { scope: "keyword.control, string", settings: { foreground: "#333333" } },
    { scope: "source.js keyword", settings: { foreground: "#999999" } },
  ];

  it("flattens scopes and resolves by prefix", () => {
    const table = scopeTable(tokenColors);
    expect(lookup(table, "keyword.control.flow").foreground).toBe("#333333");
    expect(lookup(table, "keyword.other").foreground).toBe("#222222");
    expect(table["source.js keyword"]).toBeUndefined();
  });

  it("produces specs for lezer tags", () => {
    const specs = highlightSpecs(tokenColors);
    const comment = specs.find((s) => s.tag.includes(t.comment));
    expect(comment).toMatchObject({ color: "#111111", fontStyle: "italic" });
    expect(specs.find((s) => s.tag.includes(t.controlKeyword)).color).toBe("#333333");
  });

  it("falls back to Dark+ colors", () => {
    expect(highlightSpecs([]).find((s) => s.tag.includes(t.string)).color).toBe("#CE9178");
  });
});

describe("StateCache hibernation", () => {
  it("drops clean states after the timeout but never dirty ones", () => {
    const cache = new StateCache();
    cache.park("clean", { dirty: false }, 0);
    cache.park("dirty", { dirty: true }, 0);
    expect(cache.sweep(HIBERNATE_AFTER_MS - 1)).toEqual([]);
    expect(cache.sweep(HIBERNATE_AFTER_MS)).toEqual(["clean"]);
    expect(cache.isDirty("dirty")).toBe(true);
    expect(cache.take("dirty").dirty).toBe(true);
    expect(cache.size).toBe(0);
  });

  it("retains only live panels", () => {
    const cache = new StateCache();
    cache.park("a", { dirty: true });
    cache.park("b", { dirty: true });
    cache.retain(new Set(["b"]));
    expect(cache.peek("a")).toBeNull();
    expect(cache.peek("b")).not.toBeNull();
  });
});
