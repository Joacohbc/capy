// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it, vi } from "vitest";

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

import TabBar from "@/layout/TabBar.svelte";

let shown = null;
let target = null;

afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  target = null;
  document.body.replaceChildren();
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
