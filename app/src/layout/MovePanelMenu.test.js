// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("@/lib/ipc.js", () => ({ invoke: vi.fn(), isWebMode: () => false, isTauriRuntime: () => false, listen: async () => () => {} }));
vi.mock("@/lib/window.js", () => ({
  getCurrentWindow: () => ({
    isMaximized: async () => false,
    onResized: async () => () => {},
    minimize: () => {},
    toggleMaximize: () => {},
    close: () => {},
  }),
}));

import { setLang } from "@/lib/i18n.js";
import MovePanelMenu from "@/layout/MovePanelMenu.svelte";

const t2 = { id: "t2", title: null, tree: null, focus: null };
const targets = [
  { id: "pinned", target: { kind: "pinned" }, tab: null },
  { id: "unpin", target: { kind: "tab", tabId: "t1" }, tab: null },
  { id: "newTab", target: { kind: "newTab", spaceId: "w-main" }, tab: null },
  { id: "t2", target: { kind: "tab", tabId: "t2" }, tab: t2 },
];

let shown = null;
let target = null;

beforeEach(() => setLang("es"));

afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  target = null;
  document.body.replaceChildren();
  setLang("es");
});

function show(overrides = {}) {
  const onPick = overrides.onPick ?? vi.fn();
  const onClose = overrides.onClose ?? vi.fn();
  const props = {
    targets,
    at: { right: 16, top: 40 },
    labelFor: (tab) => `Pestaña ${tab.id}`,
    iconOf: () => ({ name: "terminal", tone: "--kind-terminal" }),
    onPick,
    onClose,
    ...overrides,
  };
  target = document.body.appendChild(document.createElement("div"));
  shown = mount(MovePanelMenu, { target, props });
  flushSync();
  const menu = target.querySelector('[role="menu"]');
  const items = [...target.querySelectorAll('button[role="menuitem"]')];
  return { menu, items, onPick, onClose };
}

function press(element, key) {
  element.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  flushSync();
}

const textOf = (element) => element.textContent.replace(/\s+/g, " ").trim();

it("shows one menuitem button with its icon for every target", () => {
  const { menu, items } = show();

  expect(menu).not.toBeNull();
  expect(items).toHaveLength(targets.length);
  expect(items.map((item) => item.tagName)).toEqual(targets.map(() => "BUTTON"));
  expect(items.map(textOf)).toEqual([
    "Fijar en la barra lateral",
    "Quitar de la barra",
    "Pestaña nueva",
    "Pestaña t2",
  ]);
  for (const item of items) {
    expect(item.querySelector("svg, img"), `icon of ${textOf(item)}`).not.toBeNull();
  }
});

it("focuses the first item when it opens", () => {
  const { items } = show();
  expect(document.activeElement).toBe(items[0]);
});

it("moves the focus with the arrows, wrapping at both ends, and with Home and End", () => {
  const { items } = show();

  press(items[0], "ArrowDown");
  expect(document.activeElement).toBe(items[1]);
  press(items[1], "ArrowDown");
  expect(document.activeElement).toBe(items[2]);

  press(items[2], "ArrowUp");
  expect(document.activeElement).toBe(items[1]);

  press(items[1], "End");
  expect(document.activeElement).toBe(items[3]);
  press(items[3], "ArrowDown");
  expect(document.activeElement).toBe(items[0]);
  press(items[0], "ArrowUp");
  expect(document.activeElement).toBe(items[3]);
  press(items[3], "Home");
  expect(document.activeElement).toBe(items[0]);
});

it("picks the focused item with Enter", () => {
  const { items, onPick } = show();
  items[2].focus();
  press(items[2], "Enter");

  expect(onPick).toHaveBeenCalledTimes(1);
  expect(onPick).toHaveBeenCalledWith(targets[2].target);
});

it("picks an item with a click", () => {
  const { items, onPick } = show();
  items[3].click();
  flushSync();

  expect(onPick).toHaveBeenCalledTimes(1);
  expect(onPick).toHaveBeenCalledWith(targets[3].target);
});

it("closes with Escape without picking and keeps the event from reaching window", () => {
  const { items, onPick, onClose } = show();
  const onWindowKey = vi.fn();
  window.addEventListener("keydown", onWindowKey);
  try {
    items[1].focus();
    press(items[1], "Escape");
  } finally {
    window.removeEventListener("keydown", onWindowKey);
  }

  expect(onClose).toHaveBeenCalledTimes(1);
  expect(onPick).not.toHaveBeenCalled();
  expect(onWindowKey).not.toHaveBeenCalled();
});

it.each(["Escape", "Tab"])("gives the focus back with %s to what had it", (key) => {
  const note = document.body.appendChild(document.createElement("input"));
  note.focus();
  const { items, onClose } = show();
  expect(document.activeElement).toBe(items[0]);
  press(items[0], key);
  expect(onClose).toHaveBeenCalledTimes(1);
  expect(document.activeElement).toBe(note);
  note.remove();
});

it("closes once on mousedown outside and not on mousedown inside", () => {
  const { items, onClose } = show();

  items[1].dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
  flushSync();
  expect(onClose).not.toHaveBeenCalled();

  const outside = document.body.appendChild(document.createElement("div"));
  outside.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
  flushSync();
  expect(onClose).toHaveBeenCalledTimes(1);
});
