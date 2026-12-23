import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ tauriWriteImage: vi.fn(), isTauriRuntime: vi.fn() }));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  readImage: vi.fn(),
  readText: vi.fn(),
  writeImage: mocks.tauriWriteImage,
  writeText: vi.fn(),
}));
vi.mock("@/lib/ipc.js", () => ({ isTauriRuntime: mocks.isTauriRuntime }));

import { canWriteImage, writeImage } from "@/lib/clipboard.js";

describe("copying an image", () => {
  beforeEach(() => vi.unstubAllGlobals());

  it("sends the bytes of a pending PNG to the desktop clipboard", async () => {
    mocks.isTauriRuntime.mockReturnValue(true);
    await writeImage(Promise.resolve(new Blob([new Uint8Array([1, 2])], { type: "image/png" })));
    expect([...mocks.tauriWriteImage.mock.calls[0][0]]).toEqual([1, 2]);
  });

  it("hands the pending PNG to the browser before waiting for it", () => {
    mocks.isTauriRuntime.mockReturnValue(false);
    const write = vi.fn(async () => {});
    vi.stubGlobal("navigator", { clipboard: { write } });
    vi.stubGlobal("ClipboardItem", class { constructor(items) { this.items = items; } });
    const pending = new Promise(() => {});
    expect(canWriteImage()).toBe(true);
    void writeImage(pending);
    expect(write.mock.calls[0][0][0].items["image/png"]).toBe(pending);
  });

  it("is unavailable in a browser without image support", () => {
    mocks.isTauriRuntime.mockReturnValue(false);
    vi.stubGlobal("navigator", {});
    expect(canWriteImage()).toBe(false);
  });
});
