// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/lib/ipc.js", () => ({ invoke: mocks.invoke, listen: async () => () => {}, isWebMode: () => false, isTauriRuntime: () => true }));

import StashView from "@/git/StashView.svelte";

let shown = null;
beforeEach(() => {
  mocks.invoke.mockReset().mockImplementation(async (command) => (command === "git_stash_list" ? [{ index: 0, message: "wip", time: 100 }] : null));
});
afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  document.body.replaceChildren();
});

it("shows the delete stash button as an icon with a label", async () => {
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(StashView, { target, props: { root: "/repo", onNotice: vi.fn(), onConfirm: vi.fn(), onChanged: vi.fn() } });
  flushSync();
  await vi.waitFor(() => expect(target.querySelector(".tools button.danger")).not.toBeNull());
  const button = target.querySelector(".tools button.danger");
  expect(button.querySelector("svg")).not.toBeNull();
  expect(button.getAttribute("aria-label")).toBe("Borrar");
  expect(button.title).toBe("Borrar");
});
