import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/lib/ipc.js", () => ({ invoke, isWebMode: () => true }));
import { TransportClosedError } from "@/lib/web-transport.js";
import { dropBackup, onFlush, saveBackup, saveWaiting } from "@/editor/backups.js";

const sent = () => invoke.mock.calls.map(([cmd, { key, json }]) => [cmd.replace("backup_", ""), key, json].filter((x) => x !== undefined).join(" "));
const isCut = () => invoke.mockRejectedValue(new TransportClosedError("closed"));
const isBack = () => invoke.mockReset().mockResolvedValue(null);

describe("the backups of the editors", () => {
  beforeEach(async () => {
    isBack();
    await saveWaiting();
    invoke.mockClear();
  });

  it("writes, once, the last one that could not be written", async () => {
    isCut();
    await saveBackup("a", "1");
    await saveBackup("a", "2");
    expect(await saveWaiting()).toBe(false);
    isBack();
    expect(await saveWaiting()).toBe(true);
    await saveWaiting();
    expect(sent()).toEqual(["write a 2"]);
  });

  it("deletes it when it is back, so a file that was saved or closed does not return", async () => {
    isCut();
    await saveBackup("b", "1");
    await dropBackup("b");
    isBack();
    await saveWaiting();
    expect(sent()).toEqual(["delete b"]);
  });

  it("has one on its way at a time, and then the last", async () => {
    let end;
    invoke.mockReturnValueOnce(new Promise((resolve) => (end = resolve)));
    const first = saveBackup("c", "1");
    saveBackup("c", "2");
    saveBackup("c", "3");
    expect(sent()).toEqual(["write c 1"]);
    end();
    await first;
    expect(sent()).toEqual(["write c 1", "write c 3"]);
  });

  it("also writes what an editor was going to write in a moment, and what comes meanwhile", async () => {
    const typed = ["now", "later"];
    const stop = onFlush(() => typed.length && void saveBackup("d", typed.shift()));
    expect(await saveWaiting()).toBe(true);
    stop();
    expect(sent()).toEqual(["write d now", "write d later"]);
  });

  it("goes on with the last one when the server refuses the one before", async () => {
    let refuse;
    invoke.mockReturnValueOnce(new Promise((_, reject) => (refuse = reject)));
    const first = saveBackup("f", "1");
    dropBackup("f");
    refuse("too big");
    expect(await first).toBe(true);
    expect(sent()).toEqual(["write f 1", "delete f"]);
  });

  it("does not send what would close the connection, and says that it is only here", async () => {
    // 8 MiB of quotes, which travel as 16.
    await saveBackup("e", '"'.repeat(8 * 1024 * 1024));
    expect(await saveWaiting()).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
    await dropBackup("e");
  });
});
