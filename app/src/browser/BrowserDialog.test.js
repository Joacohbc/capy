// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), readText: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, isTauriRuntime: () => true, isWebMode: () => false }));
vi.mock("@/lib/clipboard.js", () => ({ readText: mocks.readText }));

import { featuresFromHello, setFeatures } from "@/lib/platform.js";
import BrowserDialog from "@/browser/BrowserDialog.svelte";

const BROWSERS = [{ id: "chrome", name: "Chrome", profiles: ["default"] }];
let shown = null;
let target = null;

beforeEach(() => {
  Object.defineProperty(Comment, Symbol.hasInstance, { configurable: true, value: (node) => node?.nodeType === 8 });
  mocks.invoke.mockReset().mockImplementation(async (command) => {
    if (command === "browser_list") return BROWSERS;
    if (command === "web_browsers") return [];
    if (command === "sys_ports") return [];
    return null;
  });
  mocks.readText.mockReset().mockResolvedValue("");
  target = document.body.appendChild(document.createElement("div"));
});

afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  target?.remove();
  target = null;
  document.body.replaceChildren();
});

function show(props = {}) {
  const callbacks = {
    onOpen: vi.fn(),
    onLaunch: vi.fn(),
    onWebPanel: vi.fn(),
    onSave: vi.fn(),
    onDelete: vi.fn(),
    onClose: vi.fn(),
  };
  const all = { ...callbacks, ...props };
  shown = mount(BrowserDialog, { target, props: all });
  flushSync();
  const input = () => target.querySelector('input[aria-label="Dirección"]');
  const nameInput = () => target.querySelector('input[aria-label="Nombre"]');
  const primary = () => target.querySelector("button.primary");
  const chip = (text) => [...target.querySelectorAll("button.chip")].find((b) => b.textContent.includes(text));
  return { target, ...all, input, nameInput, primary, chip };
}

function type(input, value) {
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}

async function loaded() {
  await vi.waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("browser_list"));
  await new Promise((resolve) => setTimeout(resolve));
  flushSync();
}

function withUserBrowser() {
  const others = mocks.invoke.getMockImplementation();
  mocks.invoke.mockImplementation(async (command) => (command === "web_browsers" ? [{ id: "chrome", name: "Chrome", profiles: [{ id: "Default", name: "Me" }] }] : others(command)));
}

describe("BrowserDialog", () => {
  it("fills and announces a link found in the clipboard", async () => {
    mocks.readText.mockResolvedValue("https://clip.dev");
    const view = show();
    await vi.waitFor(() => expect(view.input().value).toBe("https://clip.dev/"));
    expect(view.target.textContent).toContain("Link del portapapeles");
  });

  it("selects a panel by default", async () => {
    const view = show();
    await loaded();
    expect(view.chip("En un panel").classList.contains("on")).toBe(true);
  });

  it("fills the address of an active HTTP port when clicked", async () => {
    mocks.invoke.mockImplementation(async (command) => {
      if (command === "sys_ports") return [{ port: 3000, http: true, pid: 1, name: "vite" }];
      if (command === "browser_list") return BROWSERS;
      if (command === "web_browsers") return [];
      return null;
    });
    const view = show();
    await vi.waitFor(() => expect([...view.target.querySelectorAll("button.chip")].some((b) => b.textContent.includes(":3000"))).toBe(true));
    [...view.target.querySelectorAll("button.chip")].find((b) => b.textContent.includes(":3000")).click();
    flushSync();
    expect(view.input().value).toBe("http://localhost:3000/");
  });

  it("launches the user's browser alone with an empty address", async () => {
    withUserBrowser();
    const view = show();
    await loaded();
    view.chip("En tu navegador").click();
    flushSync();
    expect(view.primary().disabled).toBe(false);
    view.primary().click();
    flushSync();
    expect(view.onLaunch).toHaveBeenCalledTimes(1);
    expect(view.onLaunch).toHaveBeenCalledWith(expect.objectContaining({ url: null, app: false }));
  });

  it("cannot open a panel or a window without an address", async () => {
    const view = show();
    await loaded();
    expect(view.primary().disabled).toBe(true);
    view.chip("En una ventana").click();
    flushSync();
    expect(view.primary().disabled).toBe(true);
  });

  it("opens a page in a window with Ctrl+Enter in panel mode", async () => {
    const view = show();
    await loaded();
    type(view.input(), "https://a.b");
    await vi.waitFor(() => expect(view.primary().disabled).toBe(false));
    view.input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
    flushSync();
    expect(view.onLaunch).toHaveBeenCalledTimes(1);
    expect(view.onLaunch).toHaveBeenCalledWith(expect.objectContaining({ url: "https://a.b/", app: true }));
    expect(view.onOpen).not.toHaveBeenCalled();
  });

  it("keeps editing the open panel when Ctrl+Enter is pressed with a current panel", async () => {
    const current = { url: "https://a.b/", browser: "chrome", profile: "default", window: false };
    const view = show({ url: "https://a.b/", current });
    await vi.waitFor(() => expect(view.primary().disabled).toBe(false));
    view.input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
    flushSync();
    expect(view.onLaunch).not.toHaveBeenCalled();
    expect(view.onOpen).toHaveBeenCalledTimes(1);
  });

  it("refuses another machine's http address in a panel", async () => {
    const view = show({ url: "http://192.168.1.5:3000" });
    await vi.waitFor(() => expect(view.primary().disabled).toBe(false));
    view.primary().click();
    flushSync();
    expect(view.target.querySelector(".error")).not.toBeNull();
    expect(view.onOpen).not.toHaveBeenCalled();
    expect(view.onLaunch).not.toHaveBeenCalled();
    expect(view.onSave).not.toHaveBeenCalled();
  });

  it("refuses another machine's http address in a named window", async () => {
    const view = show({ url: "http://192.168.1.5:3000", place: "window" });
    await loaded();
    type(view.nameInput(), "Docs");
    expect(view.primary().textContent.trim()).toBe("Guardar y abrir");
    view.primary().click();
    flushSync();
    expect(view.target.querySelector(".error")).not.toBeNull();
    expect(view.onSave).not.toHaveBeenCalled();
    expect(view.onLaunch).not.toHaveBeenCalled();
  });

  it("opens another machine's http address in an unnamed window", async () => {
    const view = show({ url: "http://192.168.1.5:3000", place: "window" });
    await loaded();
    view.primary().click();
    flushSync();
    expect(view.target.querySelector(".error")).toBeNull();
    expect(view.onLaunch).toHaveBeenCalledTimes(1);
    expect(view.onLaunch).toHaveBeenCalledWith(expect.objectContaining({ url: "http://192.168.1.5:3000/", app: true }));
    expect(view.onOpen).not.toHaveBeenCalled();
    expect(view.onSave).not.toHaveBeenCalled();
  });

  it("opens another machine's http address in the user's browser", async () => {
    const view = show({ url: "http://192.168.1.5:3000" });
    await loaded();
    view.chip("En tu navegador").click();
    flushSync();
    view.primary().click();
    flushSync();
    expect(view.target.querySelector(".error")).toBeNull();
    expect(view.onLaunch).toHaveBeenCalledTimes(1);
    expect(view.onLaunch).toHaveBeenCalledWith(expect.objectContaining({ url: "http://192.168.1.5:3000/", app: false }));
    expect(view.onOpen).not.toHaveBeenCalled();
  });

  it("refuses other schemes in a panel, a window and the user's browser", async () => {
    for (const place of ["panel", "window", "browser"]) {
      const view = show({ url: "ftp://a.b", place });
      if (place === "panel") await vi.waitFor(() => expect(view.primary().disabled).toBe(false));
      else await loaded();
      expect(view.primary().disabled, place).toBe(false);
      view.primary().click();
      flushSync();
      expect(view.target.querySelector(".error"), place).not.toBeNull();
      expect(view.onOpen, place).not.toHaveBeenCalled();
      expect(view.onLaunch, place).not.toHaveBeenCalled();
      expect(view.onSave, place).not.toHaveBeenCalled();
      unmount(shown);
      shown = null;
      view.target.remove();
    }
  });

  it("saves a named window panel and then opens it as a window", async () => {
    const view = show({ url: "https://a.b", place: "window" });
    await loaded();
    type(view.nameInput(), "Docs");
    view.primary().click();
    flushSync();
    expect(view.onSave).toHaveBeenCalledTimes(1);
    expect(view.onSave).toHaveBeenCalledWith(expect.objectContaining({ name: "Docs", url: "https://a.b/", window: true }), null);
    expect(view.onLaunch).toHaveBeenCalledTimes(1);
    expect(view.onLaunch).toHaveBeenCalledWith(expect.objectContaining({ url: "https://a.b/", app: true }));
    expect(view.onSave.mock.invocationCallOrder[0]).toBeLessThan(view.onLaunch.mock.invocationCallOrder[0]);
  });

  it("selects the link of the clipboard, so that typing replaces it", async () => {
    mocks.readText.mockResolvedValue("https://clip.dev");
    const view = show();
    await vi.waitFor(() => expect(view.input().selectionEnd).toBe("https://clip.dev/".length));
    expect(view.input().selectionStart).toBe(0);
  });

  it("saves the name also with Ctrl+Enter, as a window", async () => {
    const view = show({ url: "https://a.b" });
    await loaded();
    type(view.nameInput() ?? view.target.querySelector('input[maxlength="60"]'), "Docs");
    view.input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
    expect(view.onSave).toHaveBeenCalledWith(expect.objectContaining({ name: "Docs", window: true }), null);
    expect(view.onLaunch).toHaveBeenCalledWith(expect.objectContaining({ url: "https://a.b/", app: true }));
  });

  it("only saves with Ctrl+Enter while it edits a saved panel", async () => {
    const panel = { name: "Docs", url: "https://a.b/", window: false, browser: null, profile: null };
    const view = show({ webPanels: [panel] });
    await loaded();
    view.target.querySelector("button.edit").click();
    flushSync();
    view.input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
    expect(view.onSave).toHaveBeenCalledWith(expect.objectContaining({ name: "Docs", window: false }), "Docs");
    expect(view.onLaunch).not.toHaveBeenCalled();
    expect(view.onOpen).not.toHaveBeenCalled();
  });

  it("keeps an address with a password out of panels only", async () => {
    const view = show({ url: "https://u:p@a.b/" });
    await loaded();
    view.primary().click();
    flushSync();
    expect(view.target.querySelector(".error")).not.toBeNull();
    expect(view.onOpen).not.toHaveBeenCalled();
    view.chip("En tu navegador").click();
    flushSync();
    view.primary().click();
    expect(view.onLaunch).toHaveBeenCalledWith(expect.objectContaining({ url: "https://u:p@a.b/", app: false }));
  });

  it("says when the system browser will be used", async () => {
    const view = show({ place: "browser" });
    await vi.waitFor(() => expect(view.target.textContent).toContain("se usa el navegador del sistema"));
  });

  it("opens with Enter or Ctrl+Enter right after choosing a port", async () => {
    mocks.invoke.mockImplementation(async (command) => ({ sys_ports: [{ port: 3000, http: true, pid: 1, name: "vite" }], browser_list: BROWSERS })[command] ?? []);
    const view = show();
    await vi.waitFor(() => expect(view.chip(":3000")).toBeTruthy());
    view.chip(":3000").focus();
    view.chip(":3000").dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }));
    flushSync();
    expect(document.activeElement).toBe(view.input());

    view.chip(":3000").focus();
    view.chip(":3000").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
    expect(view.onLaunch).toHaveBeenCalledWith(expect.objectContaining({ url: "http://localhost:3000/", app: true }));
  });

  it("drops the refusal of a place when another is chosen", async () => {
    const view = show({ url: "http://192.168.1.5:3000" });
    await loaded();
    for (const place of ["En una ventana", "En tu navegador"]) {
      view.chip("En un panel").click();
      flushSync();
      view.primary().click();
      flushSync();
      expect(view.target.querySelector(".error"), place).not.toBeNull();
      view.chip(place).click();
      flushSync();
      expect(view.target.querySelector(".error"), place).toBeNull();
    }
  });

  it("asks for an address when there is no browser to open alone", async () => {
    const view = show({ place: "browser" });
    await loaded();
    expect(view.primary().disabled).toBe(true);
    expect(view.input().placeholder).toBe("https://… o localhost:3000");
    view.input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(view.onLaunch).not.toHaveBeenCalled();
    type(view.input(), "https://a.b");
    expect(view.primary().disabled).toBe(false);
  });

  it("has no windows in a browser: Ctrl+Enter opens the panel", async () => {
    setFeatures(featuresFromHello({ features: { webPanels: true } }));
    try {
      const view = show();
      await loaded();
      expect(view.target.querySelector(".keys").textContent).not.toContain("Ctrl+Enter");
      type(view.input(), "https://a.b");
      await vi.waitFor(() => expect(view.primary().disabled).toBe(false));
      view.input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
      flushSync();
      expect(view.onLaunch).not.toHaveBeenCalled();
      expect(view.onOpen).toHaveBeenCalledWith(expect.objectContaining({ url: "https://a.b/" }));
    } finally {
      setFeatures(featuresFromHello({ features: { desktopApps: true, webPanels: true } }));
    }
  });
});
