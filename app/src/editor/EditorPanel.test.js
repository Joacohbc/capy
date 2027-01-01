// @vitest-environment happy-dom
import { flushSync, mount, tick, unmount } from "svelte";
import { fromStore, writable } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@/lib/ipc.js", () => ({
  invoke: mocks.invoke,
  isTauriRuntime: () => true,
  isWebMode: () => false,
  listen: async () => () => {},
}));
vi.mock("@/lib/bench.js", () => ({ benchConfig: async () => ({ enabled: false }), mark: () => {} }));
vi.mock("@/icons/icons.js", () => ({ loadIcons: async () => ({}), iconUrl: () => null, setLightIcons: () => {} }));

import { EditorView } from "@codemirror/view";
import EditorPanel from "@/editor/EditorPanel.svelte";
import { stateCache } from "@/editor/session.js";
import { onLink } from "@/lib/links.js";
import { DEFAULT_SETTINGS } from "@/lib/settings.js";

const version = { mtime_ms: 1, hash: "01" };
let mounted = null;
let panels = 0;

async function mountEditor({ readOnly = false, backup = null, write }) {
  mocks.invoke.mockImplementation(async (cmd) => {
    if (cmd === "file_read") return { text: "one", version, size: 3, read_only: readOnly, highlight: true, lossy: false };
    if (cmd === "backup_read") return backup && JSON.stringify(backup);
    if (cmd === "file_write") return write();
    return null;
  });
  const target = document.createElement("div");
  document.body.append(target);
  const panel = mount(EditorPanel, { target, props: { panelId: `p${++panels}`, path: "/etc/a.txt", relativePath: "/etc/a.txt", settings: DEFAULT_SETTINGS, tokenColors: [], onDirty: () => {}, onViewState: () => {}, onFocusRequest: () => {} } });
  mounted = { panel, target };
  await vi.waitFor(() => expect(target.querySelector(".cm-content")?.textContent).toBeTruthy());
  return mounted;
}

afterEach(() => {
  if (mounted) unmount(mounted.panel);
  mounted?.target.remove();
  mounted = null;
});

describe("saving a file that cannot be written", () => {
  it("shows why the save failed and clears it once a retry works", async () => {
    let fail = true;
    const { panel, target } = await mountEditor({
      write: () => {
        if (fail) throw "sin permiso para escribir en /etc";
        return { kind: "saved", version };
      },
    });
    await panel.saveNow();
    await tick();
    expect(target.querySelector(".banner.danger")?.textContent).toContain("sin permiso para escribir en /etc");
    fail = false;
    await panel.saveNow();
    await tick();
    expect(target.querySelector(".banner.danger")).toBeNull();
  });

  it("explains that restored changes cannot be saved to a read-only file", async () => {
    const write = vi.fn();
    const { panel, target } = await mountEditor({ readOnly: true, backup: { path: "/etc/a.txt", text: "two", version }, write });
    await panel.saveNow();
    await tick();
    expect(write).not.toHaveBeenCalled();
    expect(target.querySelector(".banner.danger")).not.toBeNull();
  });
});

describe("opening at a line", () => {
  it("highlights the part an agent shows until the user edits, without taking the keyboard", async () => {
    const { panel, target } = await mountEditor({ write: () => {} });
    const lines = () => target.querySelectorAll(".cm-shownLine").length;
    panel.gotoPosition(1, 1, { focus: false });
    expect(lines()).toBe(0);
    panel.gotoPosition(1, 1, { focus: false, end: 99 });
    expect(lines()).toBe(1);
    expect(target.contains(document.activeElement)).toBe(false);
    EditorView.findFromDOM(target.querySelector(".cm-editor")).dispatch({ changes: { from: 0, insert: "x" }, userEvent: "input.type" });
    expect(lines()).toBe(0);
  });

  it("moves the cursor also when the hidden editor was kept in memory", async () => {
    mocks.invoke.mockImplementation(async (cmd) => (cmd === "file_read" ? { text: "one\ntwo\nthree", version, size: 13, read_only: false, highlight: true, lossy: false } : null));
    let scrolled = 0;
    const show = async (goto) => {
      const target = document.createElement("div");
      document.body.append(target);
      let view = null;
      const panel = mount(EditorPanel, { target, props: { panelId: "parked", path: "/w/a.txt", relativePath: "a.txt", goto, viewState: { scrollTop: 500 }, settings: DEFAULT_SETTINGS, tokenColors: [], onDirty: () => {}, onViewState: (v) => (view = v), onFocusRequest: () => {} } });
      await vi.waitFor(() => expect(target.querySelector(".cm-content")?.textContent).toBeTruthy());
      await new Promise(requestAnimationFrame);
      await new Promise(requestAnimationFrame);
      scrolled = target.querySelector(".cm-scroller").scrollTop;
      unmount(panel);
      target.remove();
      return view;
    };
    expect((await show(null)).head).toBe(0);
    expect(scrolled).toBe(500);
    expect((await show({ line: 3, col: 2 })).head).toBe(9);
    // The position it had must not come back over the line that was asked for.
    expect(scrolled).not.toBe(500);
  });
});

describe("web links", () => {
  it("follows one with Ctrl+click, and says why when nothing opens it", async () => {
    const follow = vi.fn(async () => true);
    onLink(follow);
    mocks.invoke.mockImplementation(async (cmd) => {
      if (cmd === "file_read") return { text: "see http://192.168.1.5:3000/x.", version, size: 30, read_only: false, highlight: true, lossy: false };
      if (cmd === "open_url") throw "solo enlaces https";
      return null;
    });
    const target = document.body.appendChild(document.createElement("div"));
    const onNotice = vi.fn();
    const panel = mount(EditorPanel, { target, props: { panelId: `p${++panels}`, path: "/w/b.txt", relativePath: "b.txt", settings: DEFAULT_SETTINGS, tokenColors: [], onDirty: () => {}, onViewState: () => {}, onFocusRequest: () => true, onNotice } });
    mounted = { panel, target };
    await vi.waitFor(() => expect(target.querySelector(".cm-webLink")).not.toBeNull());
    const click = () => target.querySelector(".cm-webLink").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, ctrlKey: true }));
    click();
    expect(follow).toHaveBeenCalledWith("http://192.168.1.5:3000/x");
    onLink(async () => false);
    click();
    await vi.waitFor(() => expect(onNotice).toHaveBeenCalledWith("solo enlaces https"));
  });
});

describe("an editor shown again after being hidden", () => {
  const PANEL = "shown-again";

  async function show() {
    const target = document.createElement("div");
    document.body.append(target);
    const calls = { onDirty: vi.fn(), onFocusRequest: vi.fn(), onNotice: vi.fn() };
    const panel = mount(EditorPanel, { target, props: { panelId: PANEL, path: "/w/a.txt", relativePath: "a.txt", settings: DEFAULT_SETTINGS, tokenColors: [], onViewState: () => {}, ...calls } });
    mounted = { panel, target };
    await vi.waitFor(() => expect(target.querySelector(".cm-content")?.textContent).toBeTruthy());
    const content = target.querySelector(".cm-content");
    const type = (insert) => EditorView.findFromDOM(target.querySelector(".cm-editor")).dispatch({ changes: { from: 0, insert }, userEvent: "input.type" });
    return { panel, target, content, type, ...calls };
  }

  function hide({ panel, target }) {
    unmount(panel);
    target.remove();
    mounted = null;
  }

  async function showAgain() {
    mocks.invoke.mockReset().mockImplementation(async (cmd) => {
      if (cmd === "file_read") return { text: "one", version, size: 3, read_only: false, highlight: true, lossy: false };
      if (cmd === "file_version") return version;
      if (cmd === "file_write") return { kind: "saved", version: { mtime_ms: 2, hash: "02" } };
      return null;
    });
    const first = await show();
    hide(first);
    first.onDirty.mockClear();
    first.onFocusRequest.mockClear();
    return { first, again: await show() };
  }

  const sent = (command) => mocks.invoke.mock.calls.filter(([cmd]) => cmd === command).map(([, args]) => args);

  // Before, not after: unmounting the last editor of a test parks it.
  beforeEach(() => stateCache.drop(PANEL));

  it("marks the buffer as modified and backs it up", async () => {
    const { first, again } = await showAgain();
    again.type("x");
    expect(again.onDirty).toHaveBeenCalledExactlyOnceWith(true);
    expect(again.panel.isDirty()).toBe(true);
    expect(first.onDirty).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(sent("backup_write")).toHaveLength(1), { timeout: 3000 });
    expect(JSON.parse(sent("backup_write")[0].json).text).toBe("xone");
  });

  it("saves with the shortcut", async () => {
    const { again } = await showAgain();
    again.type("x");
    again.content.dispatchEvent(new KeyboardEvent("keydown", { key: "s", code: "KeyS", keyCode: 83, ctrlKey: true, bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(sent("file_write")).toHaveLength(1));
    expect(sent("file_write")[0]).toMatchObject({ path: "/w/a.txt", text: "xone", expected: version });
    await vi.waitFor(() => expect(again.panel.isDirty()).toBe(false));
  });

  it("asks for the focus of the panel on screen", async () => {
    const { first, again } = await showAgain();
    again.content.dispatchEvent(new FocusEvent("focus"));
    expect(again.onFocusRequest).toHaveBeenCalledOnce();
    // The middle button starts no selection, which CodeMirror cannot do under happy-dom.
    again.content.dispatchEvent(new MouseEvent("mousedown", { button: 1, bubbles: true, cancelable: true }));
    expect(again.onFocusRequest).toHaveBeenCalledTimes(2);
    expect(first.onFocusRequest).not.toHaveBeenCalled();
  });

  it("tells the panel on screen why a link did not open", async () => {
    onLink(async () => false);
    mocks.invoke.mockReset().mockImplementation(async (cmd) => {
      if (cmd === "file_read") return { text: "see http://192.168.1.5:3000/x.", version, size: 30, read_only: false, highlight: true, lossy: false };
      if (cmd === "file_version") return version;
      if (cmd === "open_url") throw "solo enlaces https";
      return null;
    });
    const first = await show();
    hide(first);
    const again = await show();
    await vi.waitFor(() => expect(again.target.querySelector(".cm-webLink")).not.toBeNull());
    again.target.querySelector(".cm-webLink").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, ctrlKey: true }));
    await vi.waitFor(() => expect(again.onNotice).toHaveBeenCalledWith("solo enlaces https"));
    expect(first.onNotice).not.toHaveBeenCalled();
  });

  it("never hibernates with the edits made after coming back", async () => {
    const { again } = await showAgain();
    again.type("x");
    hide(again);
    expect(stateCache.isDirty(PANEL)).toBe(true);
    stateCache.sweep(Date.now() + 3_600_000);
    expect((await show()).content.textContent).toBe("xone");
  });
});

it("does not take the focus back when what its focus handler read changes", async () => {
  mocks.invoke.mockImplementation(async (cmd) => (cmd === "file_read" ? { text: "one", version, size: 3, read_only: false, highlight: true, lossy: false } : null));
  const [asks, layout] = [writable(0), writable(0)];
  const [asked, workspace] = [fromStore(asks), fromStore(layout)];
  const target = document.body.appendChild(document.createElement("div"));
  const palette = document.body.appendChild(document.createElement("input"));
  const onFocusRequest = vi.fn(() => workspace.current);
  const panel = mount(EditorPanel, { target, props: { panelId: `p${++panels}`, path: "/a.txt", relativePath: "a.txt", settings: DEFAULT_SETTINGS, tokenColors: [], focused: true, get focusTick() { return asked.current; }, onDirty: () => {}, onViewState: () => {}, onFocusRequest } });
  mounted = { panel, target };
  await vi.waitFor(() => expect(target.querySelector(".cm-content")?.textContent).toBeTruthy());
  palette.focus();
  asks.set(1);
  flushSync();
  expect(target.contains(document.activeElement)).toBe(true);
  expect(onFocusRequest).toHaveBeenCalled();
  palette.focus();
  layout.set(1);
  flushSync();
  expect(document.activeElement).toBe(palette);
  palette.remove();
});
