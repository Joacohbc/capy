// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import ToolMenu from "@/layout/ToolMenu.svelte";

let shown;
afterEach(async () => {
  await unmount(shown);
  document.body.replaceChildren();
});

const show = (props) => {
  shown = mount(ToolMenu, { target: document.body, props });
  flushSync();
  return document.querySelector("button.tool");
};
const open = (button) => {
  button.click();
  flushSync();
  return [...document.querySelectorAll(".menu button")];
};

it("as the title of a side bar, tells what is shown and marks it in the list", () => {
  const run = vi.fn();
  const view = (id, more) => ({ id, icon: "files", label: id, choice: true, active: false, run, ...more });
  const button = show({ heading: true, label: "Explorer", title: "Choose", entries: [view("Explorer", { active: true }), view("Boards", { why: "Only here" }), { id: "memory", icon: "archive", label: "Memory", run }] });
  expect(button.textContent.trim()).toBe("Explorer");
  expect(button.getAttribute("aria-label")).toBe("Explorer. Choose");
  const entries = open(button);
  expect(entries.map((one) => [one.getAttribute("role"), one.getAttribute("aria-checked")])).toEqual([["menuitemradio", "true"], ["menuitemradio", "false"], ["menuitem", null]]);
  entries[1].click();
  expect(run).not.toHaveBeenCalled();
  entries[2].click();
  flushSync();
  expect(run).toHaveBeenCalledOnce();
  expect(document.querySelector(".menu")).toBeNull();
  expect(document.activeElement).toBe(button);
});

it("as a tool, its entries are actions", () => {
  const entries = open(show({ icon: "globe", title: "Web", entries: [{ id: "a", icon: "globe", label: "A", active: true, run: () => {} }] }));
  expect([entries[0].getAttribute("role"), entries[0].getAttribute("aria-checked"), entries[0].querySelector(".check")]).toEqual(["menuitem", null, null]);
});
