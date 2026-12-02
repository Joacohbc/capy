// Single `ssh-status` listener for the app. Panels that depend on an SSH host (terminals,
// explorer, git, sidebar plugins) subscribe here instead of each listening on their own, so a
// space restored before its host finished connecting picks up as soon as it does.
import { listen } from "@tauri-apps/api/event";

/** Pure dispatcher, testable without Tauri. */
export function createStatusHub() {
  const connected = new Map();
  const any = new Set();

  function dispatch(payload) {
    const host = payload?.host;
    if (!host) return;
    for (const cb of [...any]) cb(host, payload.status, payload.message ?? null);
    if (payload.status !== "connected") return;
    for (const cb of [...(connected.get(host) ?? [])]) cb();
  }

  /** Calls `cb` every time `host` (re)connects. Returns the unsubscribe function. */
  function onConnected(host, cb) {
    if (!host) return () => {};
    const set = connected.get(host) ?? new Set();
    set.add(cb);
    connected.set(host, set);
    return () => {
      set.delete(cb);
      if (!set.size) connected.delete(host);
    };
  }

  /** Calls `cb(host, status, message)` for every status change of any host. */
  function onStatus(cb) {
    any.add(cb);
    return () => any.delete(cb);
  }

  return { dispatch, onConnected, onStatus };
}

const hub = createStatusHub();
let listening = null;

function ensureListening() {
  listening ??= listen("ssh-status", (ev) => hub.dispatch(ev.payload));
}

export function onSshConnected(host, cb) {
  if (!host) return () => {};
  ensureListening();
  return hub.onConnected(host, cb);
}

export function onSshStatus(cb) {
  ensureListening();
  return hub.onStatus(cb);
}
