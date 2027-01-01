import { describe, expect, it, vi } from "vitest";
import { linkFollower, panelOpener } from "@/browser/followLink.js";
import { newTabIntent } from "@/layout/newTabIntent.js";

const BROWSERS = [{ id: "chrome", name: "Chrome", profiles: ["default"] }];

function follower(overrides = {}) {
  const win = {
    hasPanels: () => true,
    intent: { drop: vi.fn() },
    browsers: vi.fn(async () => BROWSERS),
    panels: () => [],
    focus: vi.fn(),
    open: vi.fn(),
    ask: vi.fn(),
    ...overrides,
  };
  return { win, follow: linkFollower(win) };
}

describe("linkFollower", () => {
  it("opens an accepted link in a new browser panel", async () => {
    const { win, follow } = follower();
    await expect(follow("https://a.b/c")).resolves.toBe(true);
    expect(win.open).toHaveBeenCalledTimes(1);
    expect(win.open).toHaveBeenCalledWith("https://a.b/c", BROWSERS);
    expect(win.ask).not.toHaveBeenCalled();
    expect(win.focus).not.toHaveBeenCalled();
  });

  it("focuses the browser panel already showing that exact page", async () => {
    const entry = { panel: { id: "p1", kind: "browser", state: { url: "https://a.b/c", profile: "default" } } };
    const { win, follow } = follower({ panels: () => [entry] });
    await expect(follow("https://a.b/c")).resolves.toBe(true);
    expect(win.focus).toHaveBeenCalledTimes(1);
    expect(win.focus).toHaveBeenCalledWith(entry);
    expect(win.open).not.toHaveBeenCalled();
  });

  it("does not reuse the same address in an agent profile's panel", async () => {
    const entry = { panel: { id: "p2", kind: "browser", state: { url: "https://a.b/c", profile: "agent.7" } } };
    const { win, follow } = follower({ panels: () => [entry] });
    await expect(follow("https://a.b/c")).resolves.toBe(true);
    expect(win.focus).not.toHaveBeenCalled();
    expect(win.open).toHaveBeenCalledTimes(1);
    expect(win.open).toHaveBeenCalledWith("https://a.b/c", BROWSERS);
  });

  it("leaves the link outside when there is no Chromium browser", async () => {
    for (const link of ["https://a.b/c", "http://192.168.1.5:3000"]) {
      const { win, follow } = follower({ browsers: vi.fn(async () => []) });
      await expect(follow(link), link).resolves.toBe(false);
      expect(win.ask, link).not.toHaveBeenCalled();
      expect(win.open, link).not.toHaveBeenCalled();
      expect(win.focus, link).not.toHaveBeenCalled();
      expect(win.intent.drop, link).not.toHaveBeenCalled();
    }
  });

  it("leaves the link outside when asking for browsers fails", async () => {
    const { win, follow } = follower({
      browsers: vi.fn(async () => {
        throw new Error("no browsers");
      }),
    });
    await expect(follow("https://a.b/c")).resolves.toBe(false);
    expect(win.ask).not.toHaveBeenCalled();
    expect(win.open).not.toHaveBeenCalled();
    expect(win.focus).not.toHaveBeenCalled();
    expect(win.intent.drop).not.toHaveBeenCalled();
  });

  it("asks where to open addresses a panel refuses", async () => {
    for (const link of ["http://192.168.1.5:3000", "https://u:p@a.b"]) {
      const { win, follow } = follower();
      await expect(follow(link), link).resolves.toBe(true);
      expect(win.ask, link).toHaveBeenCalledTimes(1);
      expect(win.ask, link).toHaveBeenCalledWith(link);
      expect(win.open, link).not.toHaveBeenCalled();
      expect(win.focus, link).not.toHaveBeenCalled();
    }
  });

  it("ignores links that cannot open in a panel without looking for browsers", async () => {
    for (const [link, hasPanels] of [
      ["https://a.b/c", false],
      ["mailto:a@b.c", true],
    ]) {
      const browsers = vi.fn(async () => BROWSERS);
      const { win, follow } = follower({ hasPanels: () => hasPanels, browsers });
      await expect(follow(link), link).resolves.toBe(false);
      expect(browsers, link).not.toHaveBeenCalled();
      expect(win.ask, link).not.toHaveBeenCalled();
      expect(win.open, link).not.toHaveBeenCalled();
    }
  });

  it("drops a Ctrl click that happens while browsers are being looked for", async () => {
    let release;
    const pending = new Promise((resolve) => {
      release = resolve;
    });
    const intent = newTabIntent(() => 0);
    let taken = null;
    const open = vi.fn(() => {
      taken = intent.take();
    });
    const { follow } = follower({ intent, browsers: vi.fn(() => pending), open });
    const following = follow("https://a.b/c");
    intent.record({ type: "mousedown", ctrlKey: true });
    release(BROWSERS);
    await expect(following).resolves.toBe(true);
    expect(open).toHaveBeenCalledTimes(1);
    expect(taken).toBe(false);
  });
});

describe("panelOpener", () => {
  const LINK = { url: "https://a.b/" };
  const opener = (browsers) => {
    const win = { browsers: vi.fn(browsers), last: () => ({ browser: "chrome", profile: "work" }), open: vi.fn(), openOutside: vi.fn(async () => {}), ask: vi.fn() };
    return { win, open: panelOpener(win) };
  };

  it("opens a panel with the browser and profile asked for, or the last ones", async () => {
    const { win, open } = opener(async () => BROWSERS);
    await open(LINK, { isLink: true });
    await open({ ...LINK, name: "Docs", profile: "mine" }, { found: BROWSERS });
    expect(win.open.mock.calls).toEqual([[{ ...LINK, browser: "chrome", profile: "work" }], [{ ...LINK, name: "Docs", browser: "chrome", profile: "mine" }]]);
    expect(win.browsers).toHaveBeenCalledTimes(1);
    expect(win.openOutside).not.toHaveBeenCalled();
    expect(win.ask).not.toHaveBeenCalled();
  });

  it("without a Chromium opens a link outside, and asks for anything else", async () => {
    const { win, open } = opener(async () => []);
    await open(LINK, { isLink: true });
    expect(win.openOutside).toHaveBeenCalledWith(LINK.url);
    expect(win.ask).not.toHaveBeenCalled();
    await open(LINK);
    expect(win.ask).toHaveBeenCalledWith(LINK.url);
    expect(win.openOutside).toHaveBeenCalledTimes(1);
    expect(win.open).not.toHaveBeenCalled();
  });

  it("gives its error when the browsers cannot be read or nothing opens the link", async () => {
    await expect(opener(async () => Promise.reject("sin permiso")).open(LINK)).rejects.toBe("sin permiso");
    const { win, open } = opener(async () => []);
    win.openOutside.mockRejectedValue("sin xdg-open");
    await expect(open(LINK, { isLink: true })).rejects.toBe("sin xdg-open");
  });
});
