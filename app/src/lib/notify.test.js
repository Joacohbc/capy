import { afterEach, describe, expect, it, vi } from "vitest";
import { browserNotifications, notifyBrowser } from "@/lib/notify.js";

describe("browser notifications", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("only notifies once the user allowed it", () => {
    const shown = [];
    class FakeNotification {
      static permission = "default";
      constructor(title, opts) {
        shown.push({ title, ...opts });
      }
    }
    vi.stubGlobal("Notification", FakeNotification);
    expect(notifyBrowser("claude te espera", "main › api", "local:1")).toBe(false);
    FakeNotification.permission = "granted";
    expect(notifyBrowser("claude te espera", "main › api", "local:1")).toBe(true);
    expect(shown).toEqual([{ title: "claude te espera", body: "main › api", tag: "local:1", icon: "/favicon.svg" }]);
  });

  it("does not throw where only service-worker notifications exist", () => {
    class Refusing {
      static permission = "granted";
      constructor() {
        throw new TypeError("Illegal constructor");
      }
    }
    vi.stubGlobal("Notification", Refusing);
    expect(notifyBrowser("x", "y")).toBe(false);
  });

  it("says when the browser has no notifications", () => {
    vi.stubGlobal("Notification", undefined);
    expect(browserNotifications()).toBe("unsupported");
    expect(notifyBrowser("x", "y")).toBe(false);
  });
});
