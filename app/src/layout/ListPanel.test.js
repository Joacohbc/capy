// @vitest-environment happy-dom
import { createRawSnippet, flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import ListPanel from "@/layout/ListPanel.svelte";

let shown;
afterEach(async () => {
  await unmount(shown);
  document.body.replaceChildren();
});
const show = (props, html = "<div><input /><button>one</button></div>") => {
  shown = mount(ListPanel, { target: document.body, props: { label: "Skills", children: createRawSnippet(() => ({ render: () => html })), ...props } });
  flushSync();
  return document.querySelector('[role="group"]');
};

it("gives the keyboard to its filter, and on a phone or without one to itself", async () => {
  show({ focused: true });
  expect(document.activeElement.tagName).toBe("INPUT");
  await unmount(shown);
  show({ focused: false });
  expect(document.activeElement).toBe(document.body);
  await unmount(shown);
  const onPhone = show({ focused: true, touch: true });
  expect(document.activeElement).toBe(onPhone);
  await unmount(shown);
  const plain = show({ focused: true }, "<p>none</p>");
  expect(document.activeElement).toBe(plain);
});

it("asks for the focus of its panel with a click", () => {
  const onFocusRequest = vi.fn();
  show({ onFocusRequest }).dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
  expect(onFocusRequest).toHaveBeenCalledOnce();
});
