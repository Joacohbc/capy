// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ isAllowed: true, obstacle: null, enable: vi.fn(async () => {}), disable: vi.fn(async () => {}), renew: vi.fn(async () => {}) }));
vi.mock("@/lib/ipc.js", () => ({ invoke: vi.fn(async () => {}) }));
vi.mock("@/lib/push.js", () => ({ canNotify: () => mocks.isAllowed, pushObstacle: () => mocks.obstacle, enablePush: mocks.enable, disablePush: mocks.disable, renewPush: mocks.renew }));

import { setLang } from "@/lib/i18n.js";
import DeviceNotices from "@/settings/DeviceNotices.svelte";

let shown, target;
function show(device) {
  target = document.body.appendChild(document.createElement("div"));
  shown = mount(DeviceNotices, { target, props: { device, onChange: () => {} } });
  flushSync();
}
const switches = () => [...target.querySelectorAll("[role=switch]")].map((one) => [one.getAttribute("aria-checked"), one.disabled]);

beforeEach(() => {
  setLang("es");
  [mocks.isAllowed, mocks.obstacle] = [true, null];
});
afterEach(() => {
  unmount(shown);
  document.body.replaceChildren();
});

it("is on only while the browser lets it, and sees the change when the user comes back", () => {
  show({ notices: true, agentNotices: false });
  expect(switches()).toEqual([["true", false], ["false", false]]);
  [mocks.isAllowed, mocks.obstacle] = [false, "bloqueadas"];
  window.dispatchEvent(new Event("focus"));
  flushSync();
  expect(switches()).toEqual([["false", true]]);
  expect(target.textContent).toContain("bloqueadas");
  // Capy learns it too.
  expect(mocks.renew).toHaveBeenCalledTimes(2);
});

it("tells a browser that is not linked why it gets none", () => {
  show(null);
  expect(switches()).toEqual([["false", true]]);
  expect(target.textContent).toContain("no está vinculado");
});

it("asks for the permission again when capy still has a subscription without it", async () => {
  mocks.isAllowed = false;
  show({ notices: true, agentNotices: false });
  target.querySelector("[role=switch]").click();
  await vi.waitFor(() => expect(mocks.enable).toHaveBeenCalled());
  expect(mocks.disable).not.toHaveBeenCalled();
});
