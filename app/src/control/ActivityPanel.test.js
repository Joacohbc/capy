// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { expect, it, vi } from "vitest";
import ActivityPanel from "@/control/ActivityPanel.svelte";

const show = (props) => {
  const shown = mount(ActivityPanel, { target: document.body, props: { events: [], ...props } });
  flushSync();
  return shown;
};

it("asks for the history when it is shown and stops when it goes away", () => {
  const stop = vi.fn();
  const onWatch = vi.fn(() => stop);
  const shown = show({ onWatch });
  expect(onWatch).toHaveBeenCalledOnce();
  expect(stop).not.toHaveBeenCalled();
  unmount(shown);
  flushSync();
  expect(stop).toHaveBeenCalledOnce();
});

it("does not ask for the history of a Space of another machine", () => {
  const onWatch = vi.fn();
  unmount(show({ onWatch, isLocal: false }));
  expect(onWatch).not.toHaveBeenCalled();
});
