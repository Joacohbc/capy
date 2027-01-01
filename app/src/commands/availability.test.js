import { describe, expect, it } from "vitest";
import { COMMAND_FEATURES, commandAvailable } from "@/commands/availability.js";
import { CommandRegistry } from "@/commands/registry.js";
import { featuresFromHello, setFeatures } from "@/lib/platform.js";

describe("command availability", () => {
  it("keeps commands without a feature and those whose feature is offered", () => {
    expect(commandAvailable("palette.open", () => false)).toBe(true);
    expect(commandAvailable("space.connectSsh", (f) => f === "ssh")).toBe(true);
    expect(commandAvailable("space.connectSsh", () => false)).toBe(false);
  });

  it("has no web.open and needs the desktop for browser.open", () => {
    expect("web.open" in COMMAND_FEATURES).toBe(false);
    expect(COMMAND_FEATURES["browser.open"]).toBe("desktopApps");
    expect(commandAvailable("browser.open", () => false)).toBe(false);
    expect(commandAvailable("browser.open", () => true)).toBe(true);
  });

  it("a web registry never lists desktop-only commands", () => {
    setFeatures(featuresFromHello({ features: {} }));
    try {
      const registry = new CommandRegistry();
      registry.register("ssh.reconnect", "SSH", () => {});
      registry.register("tab.new", "Tab", () => {});
      expect(registry.list().map((c) => c.id)).toEqual(["tab.new"]);
      expect(registry.run("ssh.reconnect")).toBe(false);
    } finally {
      setFeatures(featuresFromHello({ features: { ssh: true, notes: true, updates: true, window: true, plugins: true, desktopNotifications: true, desktopApps: true } }));
    }
  });
});
