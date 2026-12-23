// @vitest-environment happy-dom
import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  dragHandler: null,
  stopDrop: vi.fn(),
}));

vi.mock("@/lib/ipc.js", () => ({
  invoke: mocks.invoke,
  isTauriRuntime: vi.fn(() => true),
  isWebMode: vi.fn(() => false),
  listen: vi.fn(async () => () => {}),
}));
vi.mock("@/lib/window.js", () => ({
  openDialog: vi.fn(),
  saveDialog: vi.fn(),
  getCurrentWebview: () => ({
    async onDragDropEvent(handler) {
      mocks.dragHandler = handler;
      return mocks.stopDrop;
    },
  }),
}));
vi.mock("@/lib/clipboard.js", () => ({
  readText: vi.fn(async () => ""),
  writeText: vi.fn(async () => {}),
  readImage: vi.fn(async () => null),
  writeImage: vi.fn(async () => {}),
  canWriteImage: () => false,
}));
vi.mock("@/icons/icons.js", () => ({
  loadIcons: async () => ({}),
  iconUrl: () => null,
  setLightIcons: () => {},
}));
vi.mock("carpinote-editor", async (importOriginal) => {
  const actual = await importOriginal();
  const { default: FakeNoteEditor } = await import("@/notes/FakeNoteEditor.test.svelte");
  return { ...actual, NoteEditor: FakeNoteEditor };
});

import CapyNotePanel from "@/notes/CapyNotePanel.svelte";

const mounted = [];

function mountPanel(props = {}) {
  const target = document.createElement("div");
  document.body.appendChild(target);
  const component = mount(CapyNotePanel, {
    target,
    props: {
      panelId: "panel-1",
      path: "/notes/a.capynote",
      onDirty: vi.fn(),
      onNotice: vi.fn(),
      ...props,
    },
  });
  mounted.push({ component, target });
  return { target, component };
}

async function settle(ms = 10) {
  await tick();
  await new Promise((resolve) => setTimeout(resolve, ms));
  await tick();
  flushSync();
}

beforeEach(() => {
  vi.clearAllMocks();
  globalThis.__capyFakeNoteEditor = null;
  globalThis.__capyFakeSaveNow = null;
  globalThis.__capyFakeInsertFiles = null;
  globalThis.__capyFakeIsDirty = null;
  globalThis.__capyFakeDiscard = null;
  mocks.dragHandler = null;
  mocks.invoke.mockImplementation(async (cmd) => {
    if (cmd === "note_media_bytes") return new Uint8Array([1, 2, 3]).buffer;
    throw new Error(`unexpected invoke: ${cmd}`);
  });
});

afterEach(() => {
  while (mounted.length) {
    const { component, target } = mounted.pop();
    try { unmount(component); } catch {}
    target.remove();
  }
  document.body.replaceChildren();
});

describe("CapyNotePanel", () => {
  it("tracks dirty immediately through onDirtyChange and uses NoteEditor.saveNow without DOM scraping", async () => {
    let resolveSave;
    globalThis.__capyFakeSaveNow = vi.fn(() => new Promise((resolve) => { resolveSave = resolve; }));
    globalThis.__capyFakeIsDirty = () => true;
    const onDirty = vi.fn();
    const { component } = mountPanel({ onDirty });
    await settle();
    expect(globalThis.__capyFakeNoteEditor).toBeTruthy();
    globalThis.__capyFakeNoteEditor.onDirtyChange(true);
    expect(onDirty).toHaveBeenCalledWith(true);
    expect(component.isDirty()).toBe(true);

    const saving = component.saveNow();
    expect(globalThis.__capyFakeSaveNow).toHaveBeenCalledTimes(1);
    resolveSave({ cancelled: false });
    await expect(saving).resolves.toBe(true);
  });

  it("returns false and keeps the panel open when saveNow rejects or is cancelled", async () => {
    const onDirty = vi.fn();
    const onNotice = vi.fn();
    globalThis.__capyFakeSaveNow = vi.fn(async () => { throw new Error("falló"); });
    globalThis.__capyFakeIsDirty = () => true;
    const { component } = mountPanel({ onDirty, onNotice });
    await settle();
    globalThis.__capyFakeNoteEditor.onDirtyChange(true);
    await expect(component.saveNow()).resolves.toBe(false);
    expect(component.isDirty()).toBe(true);
    expect(onDirty).not.toHaveBeenCalledWith(false);

    globalThis.__capyFakeSaveNow = vi.fn(async () => ({ cancelled: true }));
    await expect(component.saveNow()).resolves.toBe(false);
  });

  it("discard calls the editor discard so the draft is removed", async () => {
    const discarded = vi.fn(async () => {});
    globalThis.__capyFakeDiscard = discarded;
    globalThis.__capyFakeIsDirty = () => true;
    const onDirty = vi.fn();
    const { component } = mountPanel({ onDirty });
    await settle();
    globalThis.__capyFakeNoteEditor.onDirtyChange(true);
    await component.discard();
    expect(discarded).toHaveBeenCalledTimes(1);
    expect(component.isDirty()).toBe(false);
    expect(onDirty).toHaveBeenLastCalledWith(false);
  });

  it("inserts explorer path drops and native OS drops through NoteEditor.insertFiles", async () => {
    const inserted = [];
    globalThis.__capyFakeInsertFiles = vi.fn(async (files) => { inserted.push(...files); });
    const { target } = mountPanel({ remoteHost: "pi" });
    await settle();
    const root = target.querySelector(".capy-note");
    const drop = new Event("drop", { bubbles: true, cancelable: true });
    drop.dataTransfer = { types: ["text/x-capy-path"], getData: (type) => (type === "text/x-capy-path" ? "/home/pi/foto.png" : "") };
    root.dispatchEvent(drop);
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("note_media_bytes", { path: "/home/pi/foto.png", host: "pi" });
    expect(inserted).toEqual([{ path: "/home/pi/foto.png", name: "foto.png", bytes: new Uint8Array([1, 2, 3]) }]);

    mocks.invoke.mockClear();
    inserted.length = 0;
    expect(mocks.dragHandler).toBeTypeOf("function");
    mocks.dragHandler({ payload: { type: "drop", paths: ["/tmp/local.png"], position: { x: 0, y: 0 } } });
    await settle();
    expect(mocks.invoke).toHaveBeenCalledWith("note_media_bytes", { path: "/tmp/local.png", host: null });
    expect(inserted).toEqual([{ path: "/tmp/local.png", name: "local.png", bytes: new Uint8Array([1, 2, 3]) }]);
  });
});
