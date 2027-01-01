import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/lib/ipc.js", () => ({ invoke }));
import { dropBackup, saveBackup, saveWaiting } from "@/editor/backups.js";

const written = () => invoke.mock.calls.filter(([cmd]) => cmd === "backup_write").map(([, args]) => args);

describe("the backups of the editors", () => {
  beforeEach(() => invoke.mockReset());

  it("writes again, once, the last one that could not be written", async () => {
    invoke.mockRejectedValue(new Error("closed"));
    await saveBackup("a", "1");
    await saveBackup("a", "2");
    invoke.mockReset().mockResolvedValue(null);
    await saveWaiting();
    await saveWaiting();
    expect(written()).toEqual([{ key: "a", json: "2" }]);
  });

  it("forgets the one of a file that was saved or closed", async () => {
    invoke.mockRejectedValueOnce(new Error("closed")).mockResolvedValue(null);
    await saveBackup("b", "1");
    await dropBackup("b");
    await saveWaiting();
    expect(written()).toHaveLength(1);
  });
});
