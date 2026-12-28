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

import EditorPanel from "@/editor/EditorPanel.svelte";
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
