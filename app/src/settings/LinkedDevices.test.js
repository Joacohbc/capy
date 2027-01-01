// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke }));

import { setLang } from "@/lib/i18n.js";
import LinkedDevices from "@/settings/LinkedDevices.svelte";

const phone = { id: "1", name: "Chrome · Android", origin: "https://capy.example.com", created: 1_800_000_000, seen: 1_800_000_100, ends: 4_000_000_000, isThis: false };
let shown, target, asked;

function show() {
  target = document.body.appendChild(document.createElement("div"));
  shown = mount(LinkedDevices, { target, props: { onConfirm: (request) => (asked = request) } });
  flushSync();
}

beforeEach(() => {
  setLang("es");
  asked = null;
  mocks.invoke.mockReset();
});
afterEach(() => {
  unmount(shown);
  document.body.replaceChildren();
});

it("revokes only after the user confirms, and reads the list again", async () => {
  let devices = [phone];
  mocks.invoke.mockImplementation(async (command) => (command === "web_device_revoke" ? void (devices = []) : devices));
  show();
  await vi.waitFor(() => expect(target.textContent).toContain("Chrome · Android"));
  target.querySelector("button").click();
  expect(mocks.invoke).not.toHaveBeenCalledWith("web_device_revoke", expect.anything());
  expect(asked.detail).toContain("Solo vuelve con un QR nuevo");
  await asked.run();
  expect(mocks.invoke).toHaveBeenCalledWith("web_device_revoke", { id: "1" });
  await vi.waitFor(() => expect(target.textContent).toContain("Ninguno."));
});

it("revokes all after the user confirms, also with an empty list", async () => {
  mocks.invoke.mockResolvedValue([]);
  show();
  const button = () => [...target.querySelectorAll("button")].find((one) => one.textContent.includes("Revocar todos"));
  await vi.waitFor(() => expect(button()).toBeTruthy());
  button().click();
  expect(mocks.invoke).not.toHaveBeenCalledWith("web_devices_revoke_all", expect.anything());
  expect(asked.detail).toContain("la URL actual deja de servir");
  await asked.run();
  expect(mocks.invoke).toHaveBeenCalledWith("web_devices_revoke_all", {});
});

it("says when each access ends, and when it already did", async () => {
  mocks.invoke.mockResolvedValue([phone, { ...phone, id: "2", ends: 1_700_000_000 }]);
  show();
  await vi.waitFor(() => expect(target.textContent).toContain("Vence:"));
  expect(target.textContent).toContain("Venció:");
});

it("marks the browser in use, and says when it is the one to revoke", async () => {
  mocks.invoke.mockResolvedValue([{ ...phone, isThis: true }]);
  show();
  await vi.waitFor(() => expect(target.textContent).toContain("Este navegador"));
  target.querySelector("button").click();
  expect(asked.detail).toContain("Es este navegador");
});

it("says why the list cannot be read, not that it is empty", async () => {
  mocks.invoke.mockRejectedValue("no se pudo leer la lista de dispositivos");
  show();
  await vi.waitFor(() => expect(target.querySelector("[role=alert]").textContent).toContain("no se pudo leer"));
  expect(target.textContent).not.toContain("Ninguno.");
});
