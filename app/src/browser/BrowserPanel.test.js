// @vitest-environment happy-dom
import { createRawSnippet, flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), channels: [] }));
vi.mock("@/lib/ipc.js", () => ({
  invoke: mocks.invoke,
  listen: async () => () => {},
  isTauriRuntime: () => true,
  isWebMode: () => false,
  Channel: class {
    constructor() {
      mocks.channels.push(this);
    }
  },
}));
vi.mock("@/lib/window.js", () => ({ openDialog: vi.fn(async () => null), saveDialog: vi.fn(async () => null) }));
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

beforeEach(() => {
  Object.defineProperty(Comment, Symbol.hasInstance, { configurable: true, value: (node) => node?.nodeType === 8 });
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
  setFeatures(featuresFromHello({ features: { desktopApps: true } }));
  mocks.channels.length = 0;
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
  const callbacks = {
    onOpenWindow: vi.fn(),
    onChangeBrowser: vi.fn(),
    onState: vi.fn(),
    onNotice: vi.fn(),
  };
  const controls = createRawSnippet(() => ({ render: () => "<span></span>" }));
  const all = { panelId: "p1", state: SAVED, controls, ...callbacks, ...props };
  shown = mount(BrowserPanel, { target, props: all });
  flushSync();
  return all;
}

const outButton = () => target.querySelector('button[aria-label="Abrir en tu navegador: ventana o perfil…"]');
const menuButtons = () => [...target.querySelectorAll(".outside button")];

async function openProfilesMenu(expected = 3) {
  outButton().click();
  flushSync();
  await vi.waitFor(() => expect(menuButtons()).toHaveLength(expected));
}

async function deliverPage(url) {
  await vi.waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("browser_open", expect.any(Object)));
  mocks.channels.at(-1).onmessage({ kind: "page", url, title: "", saveable: false });
  flushSync();
}

describe("BrowserPanel outside menu", () => {
  it("offers a window and every profile of the user's browsers", async () => {
    show();
    await openProfilesMenu();
    expect(menuButtons().map((button) => button.textContent.trim())).toEqual(["Abrir en una ventana", "Default · Chrome", "Sesión limpia · Chrome"]);
  });

  it("opens the saved page in a window and closes the menu", async () => {
    const view = show();
    await openProfilesMenu();
    menuButtons()[0].click();
    flushSync();
    expect(view.onOpenWindow).toHaveBeenCalledTimes(1);
    expect(view.onOpenWindow).toHaveBeenCalledWith(SAVED.url, null);
    expect(target.querySelector(".outside")).toBeNull();
  });

  it("opens the saved page with a profile of the user's browser", async () => {
    const view = show();
    await openProfilesMenu();
    menuButtons().find((button) => button.textContent.includes("Default")).click();
    flushSync();
    expect(view.onOpenWindow).toHaveBeenCalledTimes(1);
    expect(view.onOpenWindow).toHaveBeenCalledWith(SAVED.url, { browser: "chrome", profile: "Default" });
    expect(target.querySelector(".outside")).toBeNull();
  });

  it("uses the address of the page shown now when it is http(s)", async () => {
    const view = show();
    await deliverPage("http://192.168.1.5/");
    await openProfilesMenu();
    menuButtons()[0].click();
    flushSync();
    expect(view.onOpenWindow).toHaveBeenCalledWith("http://192.168.1.5/", null);
  });

  it("uses the saved address when the page shown is not http(s)", async () => {
    const view = show();
    await deliverPage("about:blank");
    await openProfilesMenu();
    menuButtons()[0].click();
    flushSync();
    expect(view.onOpenWindow).toHaveBeenCalledWith(SAVED.url, null);
  });

  it("uses the saved address when the page shown is too long and came cut", async () => {
    const view = show();
    await deliverPage(`https://a.b/${"x".repeat(2036)}`);
    await openProfilesMenu();
    menuButtons()[0].click();
    flushSync();
    expect(view.onOpenWindow).toHaveBeenCalledWith(SAVED.url, null);
  });

  it("offers only a window when no browser of the user is found", async () => {
    mocks.invoke.mockImplementation(async (command) => (command === "web_browsers" ? [] : null));
    show();
    outButton().click();
    flushSync();
    await vi.waitFor(() => expect(target.querySelector(".outside")).not.toBeNull());
    await Promise.resolve();
    flushSync();
    expect(menuButtons().map((button) => button.textContent.trim())).toEqual(["Abrir en una ventana"]);
  });

  it("closes the menu with Escape or with a click outside", async () => {
    show();
    await openProfilesMenu();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    flushSync();
    expect(target.querySelector(".outside")).toBeNull();

    await openProfilesMenu();
    document.body.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    flushSync();
    expect(target.querySelector(".outside")).toBeNull();
  });

  it("closes when the user opens the menu of another panel", async () => {
    show();
    await openProfilesMenu();
    const other = document.body.appendChild(target.querySelector(".outside").cloneNode(true));
    other.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    flushSync();
    expect(target.querySelector(".outside")).toBeNull();
  });

  it("closes with a click on a control that keeps its clicks to itself", async () => {
    show();
    await openProfilesMenu();
    const button = document.body.appendChild(document.createElement("button"));
    button.addEventListener("mousedown", (e) => e.stopPropagation());
    button.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    flushSync();
    expect(target.querySelector(".outside")).toBeNull();
  });

  it("hides the tooltip of the button while its menu is open", async () => {
    show();
    expect(outButton().title).not.toBe("");
    await openProfilesMenu();
    expect(outButton().title).toBe("");
  });
});
