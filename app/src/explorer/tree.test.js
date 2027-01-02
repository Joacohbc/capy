import { describe, expect, it } from "vitest";
import { collapse, expand, explorerRoot, folderPlace, skillsRoot, flatten, formatSearchHits, MAX_EXPANDED, singleChildDir, parentOf, prune, relativeTo, resolveDir, spaceNameFor, tildify } from "@/explorer/tree.js";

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

describe("compact folders", () => {
  const listings = new Map([
    ["/r", { entries: [dir("/r/src"), file("/r/a.txt")] }],
    ["/r/src", { entries: [dir("/r/src/main")] }],
    ["/r/src/main", { entries: [dir("/r/src/main/java"), dir("/r/src/main/res")] }],
    ["/r/src/main/java", { entries: [dir("/r/src/main/java/com")] }],
    ["/r/src/main/java/com", { entries: [dir("/r/src/main/java/com/acme")] }],
    ["/r/src/main/java/com/acme", { entries: [file("/r/src/main/java/com/acme/App.java")] }],
  ]);
  const all = new Set(["/r/src", "/r/src/main", "/r/src/main/java", "/r/src/main/java/com", "/r/src/main/java/com/acme"]);

  it("joins folders whose only entry is a folder into one row", () => {
    const rows = flatten("/r", all, listings, () => true, true);
    expect(rows.map((r) => [r.name, r.depth])).toEqual([
      ["src/main", 0], ["java/com/acme", 1], ["App.java", 2], ["res", 1], ["a.txt", 0],
    ]);
    expect(rows[1]).toMatchObject({ path: "/r/src/main/java/com/acme", baseName: "acme", parent: "/r/src/main", expanded: true });
    expect(rows[1].chain).toEqual(["/r/src/main/java", "/r/src/main/java/com", "/r/src/main/java/com/acme"]);
  });

  it("keeps a compacted row collapsed when only its deepest folder is collapsed", () => {
    const open = new Set([...all].filter((p) => p !== "/r/src/main/java/com/acme"));
    const row = flatten("/r", open, listings, () => true, true).find((r) => r.name === "java/com/acme");
    expect(row.expanded).toBe(false);
  });

  it("shows every folder on its own row when compacting is off", () => {
    expect(flatten("/r", all, listings).map((r) => r.name)).toEqual(["src", "main", "java", "com", "acme", "App.java", "res", "a.txt"]);
  });

  it("ignores hidden entries when deciding a folder has a single child", () => {
    const withHidden = new Map(listings);
    withHidden.set("/r/src", { entries: [dir("/r/src/main"), file("/r/src/.DS_Store")] });
    const visible = (e) => !e.name.startsWith(".");
    expect(flatten("/r", all, withHidden, visible, true)[0].name).toBe("src/main");
    expect(singleChildDir(withHidden.get("/r/src"))).toBe(null);
  });

  it("formats index_search hits and applies visibility filters across segments", () => {
    const hits = [
      { path: "/r/src/app.js", relative: "src/app.js" },
      { path: "/r/.hidden/secret.js", relative: ".hidden/secret.js" },
      { path: "/r/README.md", relative: "README.md" },
    ];
    const visible = formatSearchHits(hits, (e) => !e.name.startsWith("."));
    expect(visible).toEqual([
      { path: "/r/src/app.js", name: "app.js", baseName: "app.js", dir: "src", relative: "src/app.js", is_dir: false },
      { path: "/r/README.md", name: "README.md", baseName: "README.md", dir: "", relative: "README.md", is_dir: false },
    ]);
  });
});

describe("folderPlace", () => {
  it("names a folder and its branch", () => {
    const home = "/home/u";
    expect(folderPlace("/home/u/projects/capy", { home, repo: { branch: "main" } })).toEqual({ label: "capy · main", hint: "~/projects/capy · main" });
    expect(folderPlace("/home/u/capy", { home, repo: { branch: null } }).label, "a detached HEAD").toBe("capy · HEAD");
    expect(folderPlace("/home/u/capy", { home }).label).toBe("capy");
    expect(folderPlace("/home/u", { home })).toEqual({ label: "~", hint: "~" });
    expect(folderPlace("/home/u2", { home })).toEqual({ label: "u2", hint: "/home/u2" });
    expect(folderPlace("/", {})).toEqual({ label: "/", hint: "/" });
    expect(folderPlace("/srv/app", { home: undefined }).hint).toBe("/srv/app");
  });
});

describe("skillsRoot", () => {
  it("is the project that the terminal is in, not the folder inside of it", () => {
    const root = (dir, repoRoot, spaceCwd = "/ws") => skillsRoot({ dir, repoRoot, spaceCwd });
    expect(root("/ws", "/ws")).toBe("/ws");
    expect(root("/ws/src/lib", "/ws")).toBe("/ws");
    expect(root("/home/u/projects", null, "/home/u"), "not those of the home folder").toBe("/home/u/projects");
    expect(root("/home/u/projects/x/src", "/home/u/projects/x", "/home/u")).toBe("/home/u/projects/x");
    expect(root("/ws/vendor/x/src", "/ws/vendor/x")).toBe("/ws/vendor/x");
    expect(root("/opt/x/src", "/opt/x")).toBe("/opt/x");
    expect(root("/opt/plain", null)).toBe("/opt/plain");
    expect(root("/wsx/src", null)).toBe("/wsx/src");
    expect(root("/mono/app/src", "/mono", "/mono/app"), "the Space is a folder of the repository").toBe("/mono/app");
    expect(root("/mono/api", "/mono", "/mono/app")).toBe("/mono");
    expect(root("/etc/x", null, "/")).toBe("/etc/x");
  });
});

describe("explorerRoot", () => {
  it("roots Files at the focused terminal's folder only while following it", () => {
    expect(explorerRoot({ follow: "terminal", terminalDir: "/opt/x", spaceCwd: "/ws" })).toBe("/opt/x");
    expect(explorerRoot({ follow: "terminal", terminalDir: null, spaceCwd: "/ws" })).toBe("/ws");
    expect(explorerRoot({ follow: "space", terminalDir: "/opt/x", spaceCwd: "/ws" })).toBe("/ws");
  });
});
