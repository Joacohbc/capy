// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import NoticeBell from "@/notices/NoticeBell.svelte";

let shown;
afterEach(() => {
  unmount(shown);
  document.body.replaceChildren();
});

it("goes away when something else takes the keyboard, and what came meanwhile was seen", () => {
  const onSeen = vi.fn();
  shown = mount(NoticeBell, { target: document.body, props: { notices: [{ id: "b", at: 1, kind: "message", title: "b", text: "" }, { id: "a", at: 0, kind: "message", title: "a", text: "" }], unseen: 1, placeOf: () => null, onOpen: () => {}, onSeen, onClear: () => {} } });
  flushSync();
  document.querySelector(".bell").click();
  flushSync();
  expect([...document.querySelectorAll(".notice")].map((one) => one.classList.contains("fresh"))).toEqual([true, false]);
  expect(onSeen).toHaveBeenCalledTimes(1);
  const palette = document.body.appendChild(document.createElement("input"));
  palette.focus();
  palette.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
  flushSync();
  expect(document.querySelector("[role=dialog]")).toBeNull();
  expect(onSeen).toHaveBeenCalledTimes(2);
  expect(document.activeElement).toBe(palette);
});
