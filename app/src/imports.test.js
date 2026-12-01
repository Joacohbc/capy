import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const SRC = import.meta.dirname;
const RELATIVE_IMPORT = /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)["']\.{1,2}\//;

function sources(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sources(path);
    return /\.(svelte|js)$/.test(name) ? [path] : [];
  });
}

describe("imports", () => {
  it("use the @/, @assets/ and @plugins/ aliases instead of relative paths", () => {
    const relative = sources(SRC).flatMap((file) =>
      readFileSync(file, "utf8")
        .split("\n")
        .map((line, i) => [line, i + 1])
        .filter(([line]) => RELATIVE_IMPORT.test(line))
        .map(([line, n]) => `${file.slice(SRC.length + 1)}:${n}: ${line.trim()}`),
    );
    expect(relative).toEqual([]);
  });
});
