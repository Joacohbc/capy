import { describe, expect, it } from "vitest";
import { afterEach } from "vitest";
import { setPluginBase } from "@/lib/platform.js";
import { appIconUrl, pluginUrl } from "@/plugins/url.js";

describe("pluginUrl", () => {
  it("uses the capy-plugin scheme on the desktop", () => {
    expect(pluginUrl("pets", "/sprites/cat.png", null)).toBe("capy-plugin://pets/sprites/cat.png");
  });

  it("uses the route capy-web named in its hello in a browser", () => {
    expect(pluginUrl("pets", "index.js", "/capy-plugin/k3y")).toBe("/capy-plugin/k3y/pets/index.js");
    expect(appIconUrl("/usr/bin/code", "Code & co", "/capy-plugin/k3y")).toBe("/capy-plugin/k3y/_appicon/%2Fusr%2Fbin%2Fcode?name=Code%20%26%20co");
  });
});

describe("plugin base from the hello", () => {
  afterEach(() => setPluginBase(null));

  it("is what pluginUrl uses by default, and only a capy-plugin route is accepted", () => {
    setPluginBase("/capy-plugin/abc");
    expect(pluginUrl("pets", "cat.png")).toBe("/capy-plugin/abc/pets/cat.png");
    setPluginBase("https://evil.example/x");
    expect(pluginUrl("pets", "cat.png")).toBe("capy-plugin://pets/cat.png");
  });
});
