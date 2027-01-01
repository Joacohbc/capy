// @vitest-environment happy-dom
import { createRawSnippet, flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), channels: [], heard: {}, dialog: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({
  invoke: mocks.invoke,
  listen: async (event, hear) => ((mocks.heard[event] = hear), () => {}),
  isTauriRuntime: () => true,
  isWebMode: () => true,
  Channel: class {
    constructor() {
      mocks.channels.push(this);
    }
  },
}));
vi.mock("@/lib/window.js", () => ({ openDialog: mocks.dialog, saveDialog: vi.fn(async () => null) }));
vi.mock("@/lib/clipboard.js", () => ({ readText: vi.fn(async () => ""), writeText: vi.fn(async () => {}) }));
vi.mock("@/icons/icons.js", () => ({ loadIcons: async () => ({}), iconUrl: () => null, setLightIcons: () => {} }));

import { featuresFromHello, setFeatures } from "@/lib/platform.js";
import BrowserPanel from "@/browser/BrowserPanel.svelte";

const CHROME = {
  id: "chrome",
  name: "Chrome",
  profiles: [
    { id: "Default", name: "Default", email: "" },
    { id: "clean", name: "clean", email: "" },
  ],
};
const SAVED = { url: "https://a.b/", browser: "chrome", profile: "default", title: "" };
let shown = null;
let target = null;
let nextPanel = 0;

beforeEach(() => {
  Object.defineProperty(Comment, Symbol.hasInstance, { configurable: true, value: (node) => node?.nodeType === 8 });
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
  setFeatures(featuresFromHello({ features: { webPanels: true } }));
  mocks.channels.length = 0;
  mocks.dialog.mockReset().mockResolvedValue(null);
  mocks.invoke.mockReset().mockImplementation(async (command) => {
    if (command === "web_browsers") return [CHROME];
    return null;
  });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({ left: 0, top: 0, width: 800, height: 600, right: 800, bottom: 600 });
  target = document.body.appendChild(document.createElement("div"));
});

afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  vi.restoreAllMocks();
  target?.remove();
  target = null;
  document.body.replaceChildren();
});

function show(props = {}) {
  const { panelId = `p${++nextPanel}`, ...rest } = props;
  const callbacks = {
    onOpenWindow: vi.fn(),
    onChangeBrowser: vi.fn(),
    onState: vi.fn(),
    onNotice: vi.fn(),
  };
  const controls = createRawSnippet(() => ({ render: () => "<span></span>" }));
  const all = { panelId, state: SAVED, controls, ...callbacks, ...rest };
  shown = mount(BrowserPanel, { target, props: all });
  flushSync();
  return all;
}

function unmountShown() {
  if (shown) unmount(shown);
  shown = null;
  flushSync();
}

const invokeCalls = (command) => mocks.invoke.mock.calls.filter(([name]) => name === command);
const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 0));
  flushSync();
};
const buttonWithText = (text) => [...target.querySelectorAll("button")].find((button) => button.textContent.replace(/\s+/g, " ").trim().includes(text));
const addressInput = () => target.querySelector('input[aria-label="Dirección"]');

async function openHere() {
  const button = buttonWithText("Abrir aquí");
  expect(button, "offers «Abrir aquí» first").toBeTruthy();
  button.click();
  flushSync();
  await vi.waitFor(() => expect(invokeCalls("browser_open").length).toBeGreaterThan(0));
  await settle();
}

function touchEvent(type, x, y) {
  const touch = { identifier: 1, clientX: x, clientY: y };
  const event = new Event(type, { bubbles: true, cancelable: true });
  for (const name of ["touches", "targetTouches", "changedTouches"]) {
    Object.defineProperty(event, name, { value: [touch] });
  }
  return event;
}

describe("BrowserPanel in a browser", () => {
  it("asks before opening and still opens on remount in the same page load", async () => {
    const view = show();
    await settle();
    expect(addressInput()?.value).toBe(SAVED.url);
    expect(buttonWithText("Abrir aquí")).toBeTruthy();
    expect(invokeCalls("browser_open")).toHaveLength(0);

    await openHere();
    expect(invokeCalls("browser_open")).toHaveLength(1);

    const before = invokeCalls("browser_open").length;
    unmountShown();
    show({ panelId: view.panelId });
    await vi.waitFor(() => expect(invokeCalls("browser_open").length).toBe(before + 1));
  });

  it("opens an agent profile with a clean session and points to the desktop", async () => {
    const view = show({ state: { ...SAVED, profile: "agent.7" } });
    await openHere();
    expect(invokeCalls("browser_open").at(-1)[1]).toMatchObject({ panel: view.panelId, profile: "clean" });
    expect(target.textContent.toLowerCase()).toContain("la página del agente está en capy de escritorio");
  });

  it("does not save a page event, but saves an address the user enters", async () => {
    const view = show();
    await openHere();
    mocks.channels.at(-1).onmessage({ kind: "page", url: "https://b.b/", title: "B", saveable: true, back: false, forward: false });
    flushSync();
    await new Promise((resolve) => setTimeout(resolve, 30));
    flushSync();
    expect(view.onState).not.toHaveBeenCalled();

    const address = addressInput();
    address.focus();
    flushSync();
    address.value = "https://c.d/";
    address.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    address.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    flushSync();
    expect(view.onState).toHaveBeenCalledWith(expect.objectContaining({ url: "https://c.d/" }));
  });

  it("has a plain external link instead of desktop browser actions", async () => {
    show();
    await openHere();
    expect(target.querySelector('button[aria-label="Iniciar sesión"]')).toBeNull();
    expect(target.querySelector('button[aria-label="Abrir en tu navegador: ventana o perfil…"]')).toBeNull();
    expect(target.querySelector('button[aria-label="Cambiar de navegador o perfil…"]')).toBeNull();

    const link = target.querySelector('a[target="_blank"]');
    expect(link).toBeTruthy();
    expect(link.getAttribute("href")).toBe(SAVED.url);
    expect(link.getAttribute("rel").split(/\s+/)).toEqual(expect.arrayContaining(["noopener", "noreferrer"]));

    mocks.channels.at(-1).onmessage({ kind: "page", url: "blob:https://a.b/1", title: "", saveable: false, back: false, forward: false });
    flushSync();
    const nonHttp = [...target.querySelectorAll("a[target='_blank']")].map((anchor) => anchor.getAttribute("href") ?? "");
    expect(nonHttp.every((href) => /^https?:/i.test(href))).toBe(true);
  });

  it("offers a clean session when the profile fails, without saving it", async () => {
    mocks.invoke.mockImplementation(async (command, args) => {
      if (command === "browser_open" && args.profile !== "clean") throw new Error("el perfil «default» está en uso por otra ventana de capy");
      return null;
    });
    const view = show();
    await openHere();
    await vi.waitFor(() => expect(buttonWithText("Abrir con una sesión limpia")).toBeTruthy());
    expect(view.onState).not.toHaveBeenCalled();

    buttonWithText("Abrir con una sesión limpia").click();
    flushSync();
    await vi.waitFor(() => expect(invokeCalls("browser_open").some(([, args]) => args.profile === "clean")).toBe(true));
    await settle();
    expect(view.onState).not.toHaveBeenCalled();
  });

  it("keeps the clean session when its tab is shown again", async () => {
    mocks.invoke.mockImplementation(async (command, args) => {
      if (command === "browser_open" && args.profile !== "clean") throw "el perfil «default» está en uso por otra ventana de capy";
      return null;
    });
    const { panelId } = show();
    await openHere();
    await vi.waitFor(() => expect((flushSync(), buttonWithText("limpia"))).toBeTruthy());
    buttonWithText("limpia").click();
    await settle();
    unmountShown();
    mocks.invoke.mockClear();
    show({ panelId });
    await settle();
    expect(invokeCalls("browser_open").map(([, args]) => args.profile)).toEqual(["clean"]);
  });

  it("links only to a page, whatever the layout of another machine says", async () => {
    show({ state: { ...SAVED, url: "javascript:alert(1)" } });
    expect(target.querySelector("a.external").hasAttribute("href")).toBe(false);
  });

  it("sends what was composed before the key that follows", async () => {
    vi.stubGlobal("matchMedia", () => ({ matches: true, addEventListener() {}, removeEventListener() {} }));
    show();
    await openHere();
    const field = target.querySelector("textarea");
    field.value += "hola";
    field.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true }));
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, bubbles: true, cancelable: true }));
    await settle();
    vi.unstubAllGlobals();
    expect(invokeCalls("browser_input").map(([, { input }]) => input.text ?? input.key)).toEqual(["hola", "\r"]);
  });

  it("asks for its page again when the connection comes back, where it was", async () => {
    show();
    await settle();
    mocks.heard["connection-back"]();
    expect(invokeCalls("browser_open")).toHaveLength(0);
    await openHere();
    mocks.channels.at(-1).onmessage({ kind: "page", url: "https://b.b/", title: "B", saveable: true, back: false, forward: false });
    mocks.heard["connection-back"]();
    await settle();
    expect(invokeCalls("browser_open").map(([, args]) => args.url)).toEqual([SAVED.url, "https://b.b/"]);
    mocks.channels.at(-1).onmessage({ kind: "page", url: "blob:https://b.b/1", title: "", saveable: false, back: true, forward: false });
    mocks.heard["connection-back"]();
    await settle();
    expect(invokeCalls("browser_open").at(-1)[1].url, "an address that a panel cannot open").toBe(SAVED.url);
  });

  it("does not ask twice for a page that came from the server", async () => {
    const view = show({ state: { ...SAVED, held: true } });
    await openHere();
    expect(view.onState).toHaveBeenCalledWith({ held: undefined });
  });

  it("does not offer a clean session when the panel is already clean", async () => {
    mocks.invoke.mockImplementation(async (command) => {
      if (command === "browser_open") throw new Error("no se pudo abrir");
      return null;
    });
    const view = show({ state: { ...SAVED, profile: "clean" } });
    await openHere();
    await vi.waitFor(() => expect(target.textContent).toContain("no se pudo abrir"));
    expect(buttonWithText("Abrir con una sesión limpia")).toBeUndefined();
    expect(view.onState).not.toHaveBeenCalled();
  });

  it("answers a file request with no paths and no picker", async () => {
    const view = show();
    await openHere();
    mocks.invoke.mockClear();
    mocks.dialog.mockClear();
    mocks.channels.at(-1).onmessage({ kind: "files", request: 7, multiple: false });
    flushSync();
    await vi.waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("browser_files", expect.objectContaining({ panel: view.panelId, request: 7, paths: [] })),
    );
    expect(mocks.dialog).not.toHaveBeenCalled();
  });

  it("scrolls with the finger, ignores a tap, and does not click after scrolling", async () => {
    show();
    await openHere();
    const view = target.querySelector(".view");
    expect(view).toBeTruthy();

    mocks.invoke.mockClear();
    view.dispatchEvent(touchEvent("touchstart", 100, 200));
    view.dispatchEvent(touchEvent("touchmove", 100, 170));
    view.dispatchEvent(touchEvent("touchend", 100, 170));
    flushSync();
    await vi.waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith(
        "browser_input",
        expect.objectContaining({ input: expect.objectContaining({ type: "wheel", dy: 30 }) }),
      ),
    );

    mocks.invoke.mockClear();
    for (const type of ["mousedown", "mouseup", "click"]) {
      view.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX: 100, clientY: 170, button: 0, buttons: type === "mousedown" ? 1 : 0 }));
    }
    flushSync();
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(mocks.invoke.mock.calls.some(([command, args]) => command === "browser_input" && args.input?.type === "mouse")).toBe(false);

    mocks.invoke.mockClear();
    view.dispatchEvent(touchEvent("touchstart", 100, 200));
    view.dispatchEvent(touchEvent("touchend", 100, 200));
    flushSync();
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(mocks.invoke.mock.calls.some(([command, args]) => command === "browser_input" && args.input?.type === "wheel")).toBe(false);
  });

  it("still opens by itself on the desktop", async () => {
    setFeatures(featuresFromHello({ features: { desktopApps: true, webPanels: true } }));
    show();
    await vi.waitFor(() => expect(invokeCalls("browser_open").length).toBe(1));
  });
});
