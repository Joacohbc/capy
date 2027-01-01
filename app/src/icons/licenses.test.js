import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, it } from "vitest";

const SCRIPT = join(import.meta.dirname, "..", "..", "scripts", "icons.mjs");

it("writes the licenses of both sets of icons beside them", () => {
  const out = mkdtempSync(join(tmpdir(), "capy-icons-"));
  try {
    execFileSync(process.execPath, [SCRIPT, out], { stdio: "pipe" });
    expect(readFileSync(join(out, "LICENSE"), "utf8")).toContain("MIT");
    const tabler = readFileSync(join(out, "TABLER-LICENSE"), "utf8");
    expect(tabler).toContain("MIT");
    expect(tabler).toContain("Paweł Kuna");
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
});
