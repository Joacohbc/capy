// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ openUrl: vi.fn() }));
vi.mock("@/lib/links.js", () => ({ openUrl: mocks.openUrl }));

import { featuresFromHello, setFeatures } from "@/lib/platform.js";
import { createApi } from "@/plugins/host.js";
import { mount as mountPorts } from "@plugins/ports-monitor/index.js";

const info = { id: "demo", name: "Demo", dir: "/plugins/demo", permissions: [] };
const section = { setBadge: () => {}, setActions: () => {} };
let created = null;

beforeEach(() => {
  mocks.openUrl.mockReset().mockResolvedValue(undefined);
  setFeatures(featuresFromHello({ features: {} }));
});

afterEach(() => {
  created?.dispose();
  created = null;
});

it("asks the app for the launcher when the desktop offers it", () => {
  setFeatures(featuresFromHello({ features: { desktopApps: true } }));
  const openWebLauncher = vi.fn();
  created = createApi(info, { openWebLauncher }, section);
  created.api.openWebLauncher("https://a.b");
  expect(openWebLauncher).toHaveBeenCalledTimes(1);
  expect(openWebLauncher).toHaveBeenCalledWith("https://a.b");
  expect(mocks.openUrl).not.toHaveBeenCalled();
});

it("opens the link outside where there is no launcher", async () => {
  const openWebLauncher = vi.fn();
  created = createApi(info, { openWebLauncher, notice: vi.fn() }, section);
  await created.api.openWebLauncher("https://a.b");
  expect(openWebLauncher).not.toHaveBeenCalled();
  expect(mocks.openUrl).toHaveBeenCalledTimes(1);
  expect(mocks.openUrl).toHaveBeenCalledWith("https://a.b");
});

it("offers the launcher in the Ports section only where it exists", () => {
  for (const desktopApps of [true, false]) {
    setFeatures(featuresFromHello({ features: { desktopApps } }));
    const setActions = vi.fn();
    const ports = { ...section, setActions, mode: "full", onMode: () => () => {} };
    created = createApi(info, { openWebLauncher: vi.fn() }, ports);
    let deliver;
    created.api.watch = (_name, _options, callback) => ((deliver = callback), () => {});
    const unmount = mountPorts(ports, document.createElement("div"), created.api);
    deliver({ value: [] });
    expect(setActions.mock.lastCall[0].map(({ label }) => label), `desktopApps: ${desktopApps}`).toEqual(desktopApps ? ["Web"] : []);
    unmount?.();
    created.dispose();
    created = null;
  }
});
