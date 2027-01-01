import { beforeEach, describe, expect, it, vi } from "vitest";
import { launchBrowser } from "@/browser/launch.js";

const profiles = (...ids) => ids.map((id) => ({ id, name: id, email: null }));
const BROWSERS = [
  { id: "chrome", name: "Chrome", profiles: profiles("clean", "Default", "Profile 1") },
  { id: "brave", name: "Brave", profiles: profiles("clean", "Default") },
];

let kept;
let browsers;
const invoke = vi.fn(async (command) => (command === "web_browsers" ? browsers : null));
const openUrl = vi.fn(async () => {});
const storage = { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value) };
const launch = (page) => launchBrowser({ invoke, openUrl, storage }, page);
const launched = () => invoke.mock.calls.filter(([command]) => command === "web_launch").map(([, args]) => args);

beforeEach(() => {
  kept = new Map();
  browsers = BROWSERS;
  invoke.mockClear();
  openUrl.mockClear();
});

describe("launchBrowser", () => {
  it("remembers the profile picked for a site, and as the last used", async () => {
    await launch({ url: "https://www.a.b/x", browser: "chrome", profile: "Profile 1", remember: true });
    await launch({ url: "https://c.d/", browser: "brave", profile: "Default", remember: true });
    await launch({ url: "https://a.b/y", app: true });
    await launch({ url: "https://new.site/" });
    expect(launched().slice(2)).toEqual([
      { browser: "chrome", profile: "Profile 1", url: "https://a.b/y", app: true },
      { browser: "brave", profile: "Default", url: "https://new.site/", app: false },
    ]);
  });

  it("never remembers a clean session", async () => {
    await launch({ url: "https://a.b/", browser: "chrome", profile: "clean", remember: true });
    expect(launched()).toEqual([{ browser: "chrome", profile: "clean", url: "https://a.b/", app: false }]);
    expect(kept.size).toBe(0);
  });

  it("remembers nothing the user did not pick", async () => {
    await launch({ url: "https://a.b/", browser: "chrome", profile: "Profile 1", app: true });
    await launch({ url: "https://a.b/", browser: "chrome", profile: "gone", remember: true });
    expect(kept.size).toBe(0);
  });

  it("remembers nothing when the browser does not start", async () => {
    invoke.mockImplementationOnce(async () => BROWSERS).mockImplementationOnce(async () => Promise.reject("no"));
    await expect(launch({ url: "https://a.b/", browser: "chrome", profile: "Default", remember: true })).rejects.toBe("no");
    expect(kept.size).toBe(0);
  });

  it("opens only the browser without an address", async () => {
    expect(await launch({ url: null, browser: "brave", profile: "Default", remember: true })).toBe(true);
    expect(launched()).toEqual([{ browser: "brave", profile: "Default", url: null, app: false }]);
    expect(kept.get("capy.web.domains")).toBe("{}");
  });

  it("uses the browser of the system when there is no Chromium", async () => {
    browsers = [];
    expect(await launch({ url: "https://a.b/", app: true })).toBe(true);
    expect(openUrl).toHaveBeenCalledExactlyOnceWith("https://a.b/");
    expect(await launch({ url: null })).toBe(false);
    expect(launched()).toEqual([]);
  });

  it("starts over when what it kept is broken", async () => {
    kept.set("capy.web.domains", "{oops");
    await launch({ url: "https://a.b/", browser: "chrome", profile: "Default", remember: true });
    expect(JSON.parse(kept.get("capy.web.domains"))).toEqual({ "a.b": { browser: "chrome", profile: "Default" } });
  });
});
