import { describe, expect, it } from "vitest";
import { collapse, expand, flatten, MAX_EXPANDED, parentOf, prune, relativeTo, resolveDir, spaceNameFor, tildify } from "@/explorer/tree.js";

const dir = (path) => ({ name: path.split("/").pop(), path, is_dir: true });
const file = (path) => ({ name: path.split("/").pop(), path, is_dir: false });

describe("explorer tree", () => {
  const listings = new Map([
    ["/r", { entries: [dir("/r/src"), file("/r/a.txt")] }],
    ["/r/src", { entries: [file("/r/src/main.rs")] }],
  ]);

  it("flattens only expanded folders", () => {
    expect(flatten("/r", new Set(), listings).map((r) => r.name)).toEqual(["src", "a.txt"]);
    const rows = flatten("/r", new Set(["/r/src"]), listings);
    expect(rows.map((r) => [r.name, r.depth])).toEqual([["src", 0], ["main.rs", 1], ["a.txt", 0]]);
    expect(rows[0].expanded).toBe(true);
  });

  it("marks expanded folders that are still loading", () => {
    const partial = new Map([["/r", listings.get("/r")]]);
    expect(flatten("/r", new Set(["/r/src"]), partial)[0].loading).toBe(true);
  });

  it("collapses descendants and bounds the expanded set", () => {
    expect([...collapse(new Set(["/r/src", "/r/src/x", "/r/srcx"]), "/r/src")]).toEqual(["/r/srcx"]);
    let set = new Set();
    for (let i = 0; i <= MAX_EXPANDED; i++) set = expand(set, `/d${i}`);
    expect(set.size).toBe(MAX_EXPANDED);
    expect(set.has("/d0")).toBe(false);
  });

  it("prunes listings of collapsed folders and computes paths", () => {
    const copy = new Map(listings);
    prune(copy, "/r", new Set());
    expect([...copy.keys()]).toEqual(["/r"]);
    expect(parentOf("/r/src/main.rs")).toBe("/r/src");
    expect(parentOf("/r")).toBe("/");
    expect(relativeTo("/r", "/r/src/main.rs")).toBe("src/main.rs");
  });

  it("skips entries the visibility filter rejects", () => {
    const listings = new Map([["/r", { entries: [{ name: ".git", path: "/r/.git", is_dir: true }, { name: "a", path: "/r/a", is_dir: false }] }]]);
    expect(flatten("/r", new Set(), listings, (e) => !e.name.startsWith(".")).map((r) => r.name)).toEqual(["a"]);
  });
});

describe("folder picker paths", () => {
  const ctx = { home: "/home/u", base: "/srv/app" };

  it("resolves typed paths against home and the current folder", () => {
    expect(resolveDir("~", ctx)).toBe("/home/u");
    expect(resolveDir("~/code/", ctx)).toBe("/home/u/code");
    expect(resolveDir("../logs", ctx)).toBe("/srv/logs");
    expect(resolveDir("/a/./b//c/..", ctx)).toBe("/a/b");
    expect(resolveDir("/../..", ctx)).toBe("/");
    expect(resolveDir("  ", ctx)).toBe("/srv/app");
  });

  it("names spaces after the folder and the host", () => {
    expect(spaceNameFor("/home/u/capy")).toBe("capy");
    expect(spaceNameFor("/", null)).toBe("/");
    expect(spaceNameFor("/srv/app/", "rbpi")).toBe("app (rbpi)");
  });

  it("shows home as ~", () => {
    expect(tildify("/home/u", "/home/u")).toBe("~");
    expect(tildify("/home/u/x", "/home/u")).toBe("~/x");
    expect(tildify("/home/uu", "/home/u")).toBe("/home/uu");
    expect(tildify("/etc", "/")).toBe("/etc");
  });
});
