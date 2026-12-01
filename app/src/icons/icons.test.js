import { describe, expect, it } from "vitest";
import { resolveIcon } from "@/icons/resolve.js";

const manifest = {
  file: "file", folder: "folder", folderExpanded: "folder-open", rootFolder: "folder-root", rootFolderExpanded: "folder-root-open",
  fileNames: { "cargo.toml": "cargo", dockerfile: "docker" },
  fileExtensions: { ts: "typescript", "d.ts": "typescript-def", rs: "rust", toml: "toml" },
  folderNames: { src: "folder-src" }, folderNamesExpanded: { src: "folder-src-open" },
  light: { fileExtensions: { toml: "toml_light" } },
};

describe("resolveIcon", () => {
  it("prefers exact file names, case-insensitively", () => {
    expect(resolveIcon(manifest, "Cargo.toml")).toBe("cargo");
    expect(resolveIcon(manifest, "Dockerfile")).toBe("docker");
  });

  it("uses the longest matching extension", () => {
    expect(resolveIcon(manifest, "index.d.ts")).toBe("typescript-def");
    expect(resolveIcon(manifest, "main.ts")).toBe("typescript");
    expect(resolveIcon(manifest, "README")).toBe("file");
  });

  it("resolves folders, expanded and root variants", () => {
    expect(resolveIcon(manifest, "src", { dir: true })).toBe("folder-src");
    expect(resolveIcon(manifest, "src", { dir: true, expanded: true })).toBe("folder-src-open");
    expect(resolveIcon(manifest, "misc", { dir: true })).toBe("folder");
    expect(resolveIcon(manifest, "x", { dir: true, root: true, expanded: true })).toBe("folder-root-open");
  });

  it("uses light variants when asked", () => {
    expect(resolveIcon(manifest, "a.toml", { light: true })).toBe("toml_light");
    expect(resolveIcon(manifest, "a.toml")).toBe("toml");
  });
});
