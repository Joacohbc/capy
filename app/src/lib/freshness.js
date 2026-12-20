// Keeps open files in step with the disk. The watcher (`file-changed`) is the fast path, but an
// event can be missed: the panel was unmounted (another tab or Space, whose files are not even
// watched), the folder was recreated, or a remote host dropped the event. So panels also compare
// the version they show against `file_version` when they come back into view or the window
// regains focus — one cheap call, no polling timers.

/** Ignores a second check of the same panel inside this window (focus + mount fire together). */
export const CHECK_THROTTLE_MS = 300;

/**
 * What to do with a buffer or view built from `known` when the disk is at `disk`.
 * - "keep": nothing newer to show (same hash, or the file is gone / the host unreachable).
 * - "reload": safe to re-read the file silently.
 * - "conflict": the buffer has unsaved changes; ask before touching it.
 * `dismissed` is the disk hash the user already chose to keep their changes over.
 */
export function externalChangeAction({ known, disk, dirty = false, dismissed = null }) {
  if (!disk) return "keep";
  if (known && disk.hash === known.hash) return "keep";
  if (!dirty) return "reload";
  return dismissed && disk.hash === dismissed ? "keep" : "conflict";
}

/**
 * Which editor banner to show, so they never stack: "external" (the disk changed and there are
 * unsaved changes), "stale" (a reload failed; the buffer is clean but outdated) or null. Edits made
 * on top of a failed reload are unsaved changes over an outdated base, so they turn into "external".
 */
export function editorBanner({ externalChange, reloadFailed, dirty }) {
  if (externalChange || (reloadFailed && dirty)) return "external";
  return reloadFailed ? "stale" : null;
}

/** Returns a function that runs `fn` at most once per `ms`. */
export function throttle(fn, ms = CHECK_THROTTLE_MS, now = () => Date.now()) {
  let last = -Infinity;
  return (...args) => {
    const t = now();
    if (t - last < ms) return;
    last = t;
    return fn(...args);
  };
}

/** What a viewer's `load()` reports to `createFileTracker`. */
export const LOAD = Object.freeze({ ok: true, failed: false, error: "error", superseded: "superseded" });

/**
 * Viewer side: loads the file through `load()` and reloads it whenever the disk moves on.
 * `load(options)` returns what happened (any value not listed counts as `LOAD.ok`):
 * - `LOAD.failed` (`false`): it could not read or render the file and still shows what it showed;
 * - `LOAD.error`: it failed and replaced the view with its own error message;
 * - `LOAD.superseded`: a newer load took over; the tracker ignores this result.
 * `onStale(true)` means the view shows an older version than the disk (a reload after a
 * successful load failed), so the shell offers "Refrescar"; `onStale(false)` clears it.
 * After a failure, checks retry only once the disk version moves on (a broken file is not
 * re-read on every focus); `refresh()` always retries.
 * `delay()` postpones reloads triggered by watcher events (bursts while a file is written).
 * `invoke` and `listen` are the IPC functions, injected so tests can drive the tracker.
 */
export function createFileTracker({ path, host = () => null, load, onStale = () => {}, delay = () => 0, invoke, listen }) {
  let known = null;
  // Disk version of the last attempt that failed, so checks do not retry the same bytes.
  let failed = null;
  let loaded = false;
  let running = null;
  let queued = null;
  let timer = null;
  let stopped = false;
  let unlisten = null;

  const version = () => invoke("file_version", { path: path(), host: host() }).catch(() => null);

  async function run(options) {
    const disk = await version();
    if (stopped) return;
    let result;
    try {
      result = await load(options);
    } catch {
      result = LOAD.failed;
    }
    if (stopped || result === LOAD.superseded) return;
    if (result === LOAD.failed || result === LOAD.error) {
      failed = disk;
      // "Older version" needs one on screen: not after a first load or the viewer's own error.
      onStale(result === LOAD.failed && loaded);
      return;
    }
    loaded = true;
    known = disk;
    failed = null;
    onStale(false);
  }

  /** Reloads now; a reload requested while one runs is folded into a single one after it (the
   *  options of the latest request win). `options` are passed to `load`. */
  function refresh(options = {}) {
    if (stopped) return Promise.resolve();
    if (running) {
      queued = options;
      return running;
    }
    running = run(options).finally(() => {
      running = null;
      if (queued && !stopped) {
        const next = queued;
        queued = null;
        refresh(next);
      }
    });
    return running;
  }

  /** Compares the shown version with the disk and reloads only when they differ. */
  async function check({ fromEvent = false } = {}) {
    if (stopped) return;
    // The running load may have read the file before this change: read it again afterwards.
    if (running) {
      queued ??= {};
      return;
    }
    const disk = await version();
    if (stopped) return;
    // A watcher event for a vanished file reloads so the viewer shows it is gone; a check on
    // focus does not, since a null version may just be an unreachable host.
    if (!disk) return fromEvent && known ? refresh() : undefined;
    if (failed && disk.hash === failed.hash) return;
    if (externalChangeAction({ known, disk }) === "reload") return refresh();
  }

  function onEvent(event) {
    if (event.payload !== path()) return;
    clearTimeout(timer);
    const ms = delay();
    if (ms > 0) timer = setTimeout(() => check({ fromEvent: true }), ms);
    else check({ fromEvent: true });
  }

  const listening = listen("file-changed", onEvent).then((un) => {
    if (stopped) un();
    else unlisten = un;
  });

  return {
    refresh,
    check,
    listening,
    stop() {
      stopped = true;
      clearTimeout(timer);
      unlisten?.();
    },
  };
}
