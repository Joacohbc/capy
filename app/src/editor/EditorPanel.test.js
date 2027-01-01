// @vitest-environment happy-dom
import { mount, tick, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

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
