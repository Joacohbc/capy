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
import TabBar from "@/layout/TabBar.svelte";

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

function tokenSvg(root, token) {
  return [...root.querySelectorAll("svg")].find((svg) => {
    for (let node = svg; node && node !== root; node = node.parentElement) {
      if ((node.getAttribute?.("style") ?? "").includes(token)) return true;
    }
    return false;
  });
}

it("shows the chat icon and the state dot of the agent in the same tab", () => {
  const tab = { id: "t1", title: null, tree: null, focus: null };
  target = document.body.appendChild(document.createElement("div"));
  shown = mount(TabBar, {
    target,
    props: {
      tabs: [tab],
      activeTab: "t1",
      showLogo: false,
      labelFor: () => "Chat",
      iconOf: () => ({ name: "chat", tone: "--kind-chat" }),
      agentOf: () => ({ name: "claude", agent: "claude", state: "waiting", icon: "/icons/claude.svg" }),
      onSelectTab: () => {},
      onCloseTab: () => {},
      onNewTab: () => {},
    },
  });
  flushSync();
  const item = target.querySelector(".tab");
  expect(item).toBeTruthy();
  expect(tokenSvg(item, "--kind-chat"), "svg of the chat").toBeTruthy();
  expect(item.querySelector(".state"), "dot of the agent state").not.toBeNull();
  expect(item.querySelector(".waiting"), "state of the agent").not.toBeNull();
});

function showBar(props) {
  target = document.body.appendChild(document.createElement("div"));
  shown = mount(TabBar, { target, props: { tabs: [], activeTab: null, showLogo: false, labelFor: () => "", iconOf: () => null, agentOf: () => null, ...props } });
  flushSync();
  return target.querySelector(".pinned");
}

it("has the button of the side bar only when something is pinned", () => {
  expect(showBar({ sideOpen: null })).toBeNull();
  unmount(shown);
  target.remove();
  const onToggleSide = vi.fn();
  const button = showBar({ sideOpen: false, onToggleSide });
  expect(button.getAttribute("aria-pressed")).toBe("false");
  expect("dropPinned" in button.dataset).toBe(true);
  button.click();
  expect(onToggleSide).toHaveBeenCalledOnce();
});

const menuOf = (title) => target.querySelector(`button[aria-haspopup="menu"][aria-label="${title}"]`);
const items = () => [...document.querySelectorAll('[role="menu"] [role="menuitem"]')];
const AGENTS = "Skills, memoria y tableros de los agentes";
const WEB = "Abrir capy en un navegador o un teléfono";
const press = (key) => {
  document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  flushSync();
};
const open = (title) => {
  menuOf(title).click();
  flushSync();
};
const entry = (id, more = {}) => ({ id, icon: "board", label: id, run: vi.fn(), ...more });

it("runs the chosen entry of a menu and closes it", () => {
  const entries = [entry("skills"), entry("boards")];
  showBar({ agentEntries: entries });
  open(AGENTS);
  expect(menuOf(AGENTS).hasAttribute("title"), "a tooltip over the menu").toBe(false);
  expect(items().map((item) => item.textContent.trim())).toEqual(["skills", "boards"]);
  items()[1].click();
  flushSync();
  expect(entries[1].run).toHaveBeenCalledOnce();
  expect(entries[0].run).not.toHaveBeenCalled();
  expect(items()).toHaveLength(0);
});

it("says why an entry cannot be used, and does not run it", () => {
  const memory = entry("memory", { why: "Solo en los espacios de esta máquina" });
  showBar({ agentEntries: [memory] });
  open(AGENTS);
  expect(items()[0].getAttribute("aria-disabled")).toBe("true");
  expect(items()[0].textContent).toContain("Solo en los espacios de esta máquina");
  items()[0].click();
  expect(memory.run).not.toHaveBeenCalled();
});

it("goes through a menu with the arrows, and Escape gives the focus back to its button", () => {
  showBar({ agentEntries: [entry("a"), entry("b"), entry("c")] });
  open(AGENTS);
  expect(document.activeElement).toBe(items()[0]);
  press("ArrowUp");
  expect(document.activeElement).toBe(items()[2]);
  press("ArrowDown");
  expect(document.activeElement).toBe(items()[0]);
  press("End");
  expect(document.activeElement).toBe(items()[2]);
  press("Escape");
  expect(items()).toHaveLength(0);
  expect(document.activeElement).toBe(menuOf(AGENTS));
});

it("gives the focus back before an entry runs, so that what it opens can take it", () => {
  let focused;
  showBar({ agentEntries: [entry("boards", { run: () => { focused = document.activeElement; } })] });
  open(AGENTS);
  items()[0].click();
  flushSync();
  expect(focused).toBe(menuOf(AGENTS));
  expect(document.activeElement).toBe(menuOf(AGENTS));
});

it("closes when something else takes the focus, like the palette", () => {
  showBar({ agentEntries: [entry("a")] });
  open(AGENTS);
  const other = document.body.appendChild(document.createElement("input"));
  other.focus();
  other.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
  flushSync();
  expect(items()).toHaveLength(0);
  expect(document.activeElement).toBe(other);
  other.remove();
});

it("keeps the focus on the button when the window loses it with the menu open", () => {
  showBar({ agentEntries: [entry("a")] });
  open(AGENTS);
  window.dispatchEvent(new Event("blur"));
  flushSync();
  expect(items()).toHaveLength(0);
  expect(document.activeElement).toBe(menuOf(AGENTS));
});

it("leaves the focus in an iframe that takes it from the window", () => {
  showBar({ agentEntries: [entry("a")] });
  open(AGENTS);
  const frame = document.body.appendChild(document.createElement("iframe"));
  const active = vi.spyOn(document, "activeElement", "get").mockReturnValue(frame);
  const focus = vi.spyOn(menuOf(AGENTS), "focus");
  window.dispatchEvent(new Event("blur"));
  flushSync();
  active.mockRestore();
  expect(items()).toHaveLength(0);
  expect(focus).not.toHaveBeenCalled();
  frame.remove();
});

it("keeps the focus on the button when it closes its own menu", () => {
  showBar({ agentEntries: [entry("a")] });
  open(AGENTS);
  open(AGENTS);
  expect(items()).toHaveLength(0);
  expect(document.activeElement).toBe(menuOf(AGENTS));
});

it("keeps the focus on the button after a click on something that cannot take it", () => {
  showBar({ agentEntries: [entry("a")] });
  open(AGENTS);
  target.querySelector(".fill").dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
  flushSync();
  expect(items()).toHaveLength(0);
  expect(document.activeElement).toBe(menuOf(AGENTS));
});

it("does not take the focus when the window loses it without a menu", () => {
  showBar({ agentEntries: [entry("a")] });
  const before = document.activeElement;
  window.dispatchEvent(new Event("blur"));
  flushSync();
  expect(document.activeElement).toBe(before);
});

it("lets Tab go on from the button of the menu", () => {
  showBar({ agentEntries: [entry("a"), entry("b")] });
  open(AGENTS);
  const tab = new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true });
  document.activeElement.dispatchEvent(tab);
  flushSync();
  expect(items()).toHaveLength(0);
  expect(document.activeElement).toBe(menuOf(AGENTS));
  expect(tab.defaultPrevented).toBe(false);
});

it("has the menu of the web only with entries, and shows that it is on", () => {
  showBar({ webEntries: [] });
  expect(menuOf(WEB)).toBeNull();
  unmount(shown);
  target.remove();
  showBar({ webEntries: [entry("browser")], webServing: true });
  expect(target.querySelector(".live")).not.toBeNull();
});

it("keeps the menu of the agents on a phone and in the editor", () => {
  showBar({ agentEntries: [entry("skills")], compact: true, editorMode: true });
  expect(menuOf(AGENTS)).not.toBeNull();
});
