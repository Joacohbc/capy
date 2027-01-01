import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), isWeb: false }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, isWebMode: () => mocks.isWeb }));

import { onLink, openLink, openUrl } from "@/lib/links.js";

beforeEach(() => {
  mocks.invoke.mockReset().mockResolvedValue(undefined);
});

describe("openLink", () => {
  it("leaves the link to the panel handler when it takes it", async () => {
    onLink(async () => true);
    await openLink("https://a.b/x");
    expect(mocks.invoke).not.toHaveBeenCalled();
  });

  it("opens the link outside when the panel handler refuses it", async () => {
    onLink(async () => false);
    await openLink("https://a.b/x");
    expect(mocks.invoke).toHaveBeenCalledTimes(1);
    expect(mocks.invoke).toHaveBeenCalledWith("open_url", { url: "https://a.b/x" });
  });
});

describe("openUrl in capy-web", () => {
  beforeEach(() => {
    mocks.isWeb = true;
    vi.stubGlobal("open", vi.fn());
  });
  afterEach(() => {
    mocks.isWeb = false;
    vi.unstubAllGlobals();
  });

  it("opens https and the http of this machine in a tab, and nothing else", async () => {
    const good = ["https://a.b/x", "http://localhost:3000/", "http://localhost/docs", "http://127.0.0.2:8080/", "http://[::1]:5/"];
    for (const url of good) await openUrl(url);
    expect(globalThis.open.mock.calls.map(([url]) => url)).toEqual(good);
    for (const bad of ["http://a.b/", "http://localhost:80@evil.com/", "http://u:p@localhost:80/", "http://localhost.evil.com/", "https:index.html#token=x", "https:/x", "http:localhost/x", "javascript:alert(1)", "file:///x", "nothing"]) await expect(openUrl(bad), bad).rejects.toThrow();
    expect(globalThis.open).toHaveBeenCalledTimes(good.length);
    expect(mocks.invoke).not.toHaveBeenCalled();
  });
});
