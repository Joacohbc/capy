import { afterEach, describe, expect, it } from "vitest";
import { featuresFromHello, hasFeature, setFeatures } from "@/lib/platform.js";

describe("platform features", () => {
  afterEach(() => setFeatures(featuresFromHello({ features: { ssh: true, notes: true, updates: true, window: true, plugins: true, desktopNotifications: true, desktopApps: true, agentPanels: true } })));

  it("the desktop offers everything", () => {
    expect(hasFeature("ssh")).toBe(true);
    expect(hasFeature("window")).toBe(true);
  });

  it("a hello turns off whatever it does not offer", () => {
    setFeatures(featuresFromHello({ webProtocolVersion: 1, features: { plugins: true } }));
    expect(hasFeature("plugins")).toBe(true);
    expect(hasFeature("ssh")).toBe(false);
    expect(hasFeature("notes")).toBe(false);
  });

  it("ignores unknown features and malformed hellos", () => {
    setFeatures(featuresFromHello({ features: { root: true } }));
    expect(hasFeature("root")).toBe(false);
    setFeatures(featuresFromHello(null));
    expect(hasFeature("updates")).toBe(false);
  });
});
