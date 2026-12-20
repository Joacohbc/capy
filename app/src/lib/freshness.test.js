import { describe, expect, it, vi } from "vitest";
import { createFileTracker, editorBanner, externalChangeAction, LOAD, throttle } from "@/lib/freshness.js";
import { StateCache } from "@/editor/states.js";

const v = (hash) => ({ mtime: 1, hash });

describe("externalChangeAction", () => {
  it("keeps the buffer when the disk has the same version", () => {
    expect(externalChangeAction({ known: v("a"), disk: v("a"), dirty: false })).toBe("keep");
    expect(externalChangeAction({ known: v("a"), disk: v("a"), dirty: true })).toBe("keep");
  });

  it("keeps the buffer when the file is gone or the host unreachable", () => {
    expect(externalChangeAction({ known: v("a"), disk: null, dirty: false })).toBe("keep");
  });

  it("reloads a clean buffer and asks before touching a dirty one", () => {
    expect(externalChangeAction({ known: v("a"), disk: v("b"), dirty: false })).toBe("reload");
    expect(externalChangeAction({ known: v("a"), disk: v("b"), dirty: true })).toBe("conflict");
    expect(externalChangeAction({ known: null, disk: v("b"), dirty: false })).toBe("reload");
  });

  it("does not ask again about a disk version the user chose to ignore", () => {
    expect(externalChangeAction({ known: v("a"), disk: v("b"), dirty: true, dismissed: "b" })).toBe("keep");
    expect(externalChangeAction({ known: v("a"), disk: v("c"), dirty: true, dismissed: "b" })).toBe("conflict");
  });

  // Bug: switching tabs parks the editor state; a change written while it was parked was missed
  // and the stale buffer came back with no warning.
  it("does not restore a parked state silently when the file changed while it was hidden", () => {
    const cache = new StateCache();
    cache.park("p1", { state: {}, dirty: false, version: v("old") });
    cache.park("p2", { state: {}, dirty: true, version: v("old") });
    const disk = v("new");
    const clean = cache.take("p1");
    const dirty = cache.take("p2");
    expect(externalChangeAction({ known: clean.version, disk, dirty: clean.dirty })).toBe("reload");
    expect(externalChangeAction({ known: dirty.version, disk, dirty: dirty.dirty })).toBe("conflict");
  });
});

describe("editorBanner", () => {
  it("never stacks banners", () => {
    expect(editorBanner({ externalChange: false, reloadFailed: false, dirty: false })).toBe(null);
    expect(editorBanner({ externalChange: false, reloadFailed: true, dirty: false })).toBe("stale");
    expect(editorBanner({ externalChange: true, reloadFailed: true, dirty: true })).toBe("external");
  });

  // Review: "Refrescar" on a failed reload discarded edits made after the banner appeared.
  it("turns edits on top of a failed reload into the unsaved-changes banner", () => {
    expect(editorBanner({ externalChange: false, reloadFailed: true, dirty: true })).toBe("external");
  });
});

describe("throttle", () => {
  it("runs at most once per window", () => {
    let now = 0;
    const fn = vi.fn();
    const run = throttle(fn, 300, () => now);
    run();
    run();
    now = 299;
    run();
    expect(fn).toHaveBeenCalledTimes(1);
    now = 300;
    run();
    expect(fn).toHaveBeenCalledTimes(2);
  });
});

function harness({ disk = v("a"), load = async () => true, delay = () => 0 } = {}) {
  const state = { disk, handlers: [], unlistened: false, stale: [] };
  const loadFn = vi.fn(load);
  const tracker = createFileTracker({
    path: () => "/w/a.md",
    load: loadFn,
    onStale: (s) => state.stale.push(s),
    delay,
    invoke: async (cmd) => {
      expect(cmd).toBe("file_version");
      return state.disk;
    },
    listen: async (_event, handler) => {
      state.handlers.push(handler);
      return () => (state.unlistened = true);
    },
  });
  const emit = (payload) => state.handlers.forEach((h) => h({ payload }));
  return { state, load: loadFn, tracker, emit };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

describe("createFileTracker", () => {
  it("reloads only when the disk version moves on", async () => {
    const { state, load, tracker, emit } = harness();
    await tracker.listening;
    await tracker.refresh();
    expect(load).toHaveBeenCalledTimes(1);
    emit("/w/a.md");
    await settle();
    expect(load).toHaveBeenCalledTimes(1);
    emit("/w/other.md");
    state.disk = v("b");
    await settle();
    expect(load).toHaveBeenCalledTimes(1);
    emit("/w/a.md");
    await settle();
    await settle();
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("catches a change missed by the watcher on check (focus regained)", async () => {
    const { state, load, tracker } = harness();
    await tracker.refresh();
    state.disk = v("b");
    await tracker.check();
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("does not reload on check when the version is unknown to the host", async () => {
    const { state, load, tracker } = harness();
    await tracker.refresh();
    state.disk = null;
    await tracker.check();
    expect(load).toHaveBeenCalledTimes(1);
    await tracker.check({ fromEvent: true });
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("reports stale when a reload fails after a successful load, and clears it on success", async () => {
    let ok = true;
    const { state, tracker } = harness({ load: async () => ok });
    await tracker.refresh();
    expect(state.stale).toEqual([false]);
    ok = false;
    state.disk = v("b");
    await tracker.check();
    expect(state.stale).toEqual([false, true]);
    ok = true;
    await tracker.refresh();
    expect(state.stale).toEqual([false, true, false]);
  });

  it("treats a thrown load as failed and a first failure as the viewer's own error", async () => {
    const { state, tracker } = harness({ load: async () => { throw new Error("x"); } });
    await tracker.refresh();
    expect(state.stale).not.toContain(true);
  });

  it("does not re-read a file that failed until its version changes", async () => {
    let ok = false;
    const { state, load, tracker } = harness({ load: async () => ok });
    await tracker.refresh();
    ok = true;
    await tracker.check();
    expect(load).toHaveBeenCalledTimes(1);
    state.disk = v("b");
    await tracker.check();
    expect(load).toHaveBeenCalledTimes(2);
    expect(state.stale).toEqual([false, false]);
  });

  it("does not retry a failed reload on focus, but Refrescar always does", async () => {
    let ok = true;
    const { state, load, tracker } = harness({ load: async () => ok });
    await tracker.refresh();
    ok = false;
    state.disk = v("b");
    await tracker.check();
    expect(load).toHaveBeenCalledTimes(2);
    await tracker.check();
    expect(load).toHaveBeenCalledTimes(2);
    ok = true;
    await tracker.refresh();
    expect(load).toHaveBeenCalledTimes(3);
    expect(state.stale).toEqual([false, true, false]);
  });

  it("ignores superseded loads and does not call the viewer's own error stale", async () => {
    let result = LOAD.superseded;
    const { state, load, tracker } = harness({ load: async () => result });
    await tracker.refresh();
    expect(state.stale).toEqual([]);
    // Nothing was recorded as shown: the next check still loads.
    result = LOAD.ok;
    await tracker.check();
    expect(load).toHaveBeenCalledTimes(2);
    result = LOAD.error;
    state.disk = v("b");
    await tracker.check();
    expect(state.stale).toEqual([false, false]);
  });

  it("passes refresh options to load and clears a stale banner on a manual success", async () => {
    let ok = true;
    const { state, load, tracker } = harness({ load: async () => ok });
    await tracker.refresh();
    ok = false;
    state.disk = v("b");
    await tracker.check();
    ok = true;
    await tracker.refresh({ keep: false });
    expect(load).toHaveBeenLastCalledWith({ keep: false });
    expect(state.stale.at(-1)).toBe(false);
  });

  it("folds a change seen during a reload into one more reload", async () => {
    let release;
    const { state, load, tracker } = harness();
    load.mockImplementationOnce(() => new Promise((r) => (release = r)));
    const first = tracker.refresh();
    await settle();
    state.disk = v("b");
    await tracker.check();
    release(true);
    await first;
    await settle();
    await settle();
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("delays event-triggered reloads and stops listening when stopped", async () => {
    vi.useFakeTimers();
    try {
      const { state, load, tracker, emit } = harness({ delay: () => 700 });
      await tracker.listening;
      await tracker.refresh();
      state.disk = v("b");
      emit("/w/a.md");
      await vi.advanceTimersByTimeAsync(600);
      expect(load).toHaveBeenCalledTimes(1);
      await vi.advanceTimersByTimeAsync(200);
      expect(load).toHaveBeenCalledTimes(2);
      tracker.stop();
      expect(state.unlistened).toBe(true);
      state.disk = v("c");
      await tracker.check();
      expect(load).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
    }
  });
});
