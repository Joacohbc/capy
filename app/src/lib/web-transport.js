/**
 * Pure WebSocket transport for running the capy UI in a browser against `capy-web`.
 *
 * Protocol:
 * - Client → Server (text JSON): first `{ type: "auth", token }`, then
 *   `{ type: "invoke", id, cmd, args?, channels? }`. A wrong token gets `{ type: "denied" }`.
 * - Server → Client (text JSON):
 *   `{ type: "hello", webProtocolVersion, features }` (first message of every connection) |
 *   `{ type: "ok", id, value }` | `{ type: "err", id, error }` |
 *   `{ type: "chan", id, data }` | `{ type: "event", event, payload }`
 *
 * Reconnection: when the socket drops, every open channel gets `{ kind: "disconnected" }`; once a
 * new socket says hello, the subscriptions in `RESUBSCRIBE` (terminals, agents) are made again on
 * the same channel object, which then gets `{ kind: "reconnected" }` or `{ kind: "gone" }`, and
 * the last call of each `REPLAY` command (per host) is sent again, as is every `plugin_watch` not
 * yet undone by its `plugin_unwatch` (one per plugin, key and host).
 * - Server → Client (binary frame, never base64):
 *   `[req_id: u32 LE][raw payload bytes]` → resolves `invoke` with `ArrayBuffer`.
 */

import { t } from "@/lib/i18n.js";

export const WEB_PROTOCOL_VERSION = 1;
const INITIAL_BACKOFF_MS = 250;

/** How to subscribe a channel again on a new connection, from the call that opened it. */
const RESUBSCRIBE = {
  term_spawn: (args, value) => ["term_attach", { host: args.host, id: value.id }],
  term_attach: (args) => ["term_attach", { host: args.host, id: args.id }],
  agents_listen: () => ["agents_listen", {}],
};

/** State the server keeps per connection or loses on restart: the last call is sent again. */
const REPLAY = new Set(["fs_watch", "file_watch", "git_watch", "agents_set", "screen_tell"]);
const MAX_BACKOFF_MS = 5000;

export class WebChannel {
  constructor() {
    this.onmessage = () => {};
  }
}

/** Rejection of calls cut by a dropped connection (as opposed to an error from the server). */
export class TransportClosedError extends Error {
  toString() {
    return this.message;
  }
}

/** Lifecycle messages only make sense to terminals; the agents channel carries agent events. */
const announces = (cmd) => cmd !== "agents_listen";

export function decodeBinaryReply(buffer) {
  if (!(buffer instanceof ArrayBuffer) || buffer.byteLength < 4) return null;
  const view = new DataView(buffer);
  const id = view.getUint32(0, true);
  return { id, payload: buffer.slice(4) };
}

export function defaultWsUrl(loc = globalThis.location) {
  const proto = loc?.protocol === "https:" ? "wss:" : "ws:";
  return `${proto}//${loc?.host ?? "127.0.0.1:7474"}/ws`;
}

/** Failed first connections before the page reports capy-web unreachable. */
export const UNREACHABLE_AFTER = 3;
/**
 * A connection without a hello by then is dropped and counts as failed: a proxy in front (a
 * Cloudflare quick tunnel) can leave the WebSocket pending forever instead of refusing it.
 */
export const HELLO_TIMEOUT_MS = 10_000;
/** How long a connection that was asleep has to say anything. */
export const PROBE_TIMEOUT_MS = 10_000;

export function createWebTransport({
  url = defaultWsUrl,
  createSocket = (u) => new WebSocket(u),
  onHello = () => {},
  token = () => null,
  onDenied = () => {},
  onUnreachable = () => {},
  onLost = () => {},
} = {}) {
  let ws = null;
  let nextReqId = 1;
  let nextChanId = 1;
  let backoffMs = INITIAL_BACKOFF_MS;
  let reconnectTimer = null;
  let disposed = false;
  let denied = false;

  const pending = new Map();
  const channels = new Map();
  const listeners = new Map();
  const queue = [];
  // Channel objects with what re-subscribes them after a reconnect: channel → [cmd, args].
  const subscriptions = new Map();
  let connectedOnce = false;
  // Connections that closed before any hello: past UNREACHABLE_AFTER the page says so instead
  // of staying blank (a proxy in front refusing the WebSocket, capy-web gone).
  let closedBeforeHello = 0;
  // The user waits for an answer: also told when the page had been connected before.
  let isRetrying = false;
  // The user left the page: it does not connect, whatever it asks for.
  let isResting = false;
  // Connections in a row that ended without a hello, since the last one that had it.
  let failures = 0;
  let probeTimer = null;
  const replay = new Map();

  /** Done with it now: the browser may take long to tell that it closed. */
  function drop(socket) {
    try {
      socket.close();
    } catch {}
    socket.onclose?.();
  }

  function ensureConnected() {
    // While a reconnect is scheduled, calls only queue: the backoff must hold.
    if (disposed || denied || isResting || ws || reconnectTimer) return;
    const socket = createSocket(typeof url === "function" ? url() : url);
    socket.binaryType = "arraybuffer";
    ws = socket;
    let helloTimer = setTimeout(() => {
      helloTimer = null;
      if (ws !== socket) return;
      drop(socket);
    }, HELLO_TIMEOUT_MS);
    const helloSeen = () => {
      clearTimeout(helloTimer);
      helloTimer = null;
    };

    socket.onopen = () => {
      if (ws !== socket) return;
      backoffMs = INITIAL_BACKOFF_MS;
      // A string is the token; `{ otk }` a one-time code from the desktop's "Abrir".
      const credential = token();
      socket.send(JSON.stringify(credential && typeof credential === "object" ? { type: "auth", ...credential } : { type: "auth", token: credential }));
      while (queue.length > 0 && socket.readyState === 1) {
        socket.send(queue.shift());
      }
    };

    socket.onmessage = (event) => {
      if (ws !== socket) return;
      clearTimeout(probeTimer);
      probeTimer = null;
      if (event.data instanceof ArrayBuffer) {
        const decoded = decodeBinaryReply(event.data);
        if (!decoded) return;
        const entry = pending.get(decoded.id);
        if (entry) {
          pending.delete(decoded.id);
          entry.resolve(decoded.payload);
        }
        return;
      }
      if (typeof event.data !== "string") return;
      let msg;
      try {
        msg = JSON.parse(event.data);
      } catch {
        return;
      }
      if (!msg || typeof msg !== "object") return;
      if (msg.type === "denied") {
        denied = true;
        drop(socket);
        onDenied(msg.reason);
        return;
      }
      if (msg.type === "hello") {
        helloSeen();
        closedBeforeHello = 0;
        isRetrying = false;
        failures = 0;
        onHello(msg);
        if (connectedOnce) {
          resubscribe();
          // For what the server forgot with the last connection, and only its panel can ask for again.
          for (const fn of [...(listeners.get("connection-back") ?? [])]) fn({ event: "connection-back" });
        }
        connectedOnce = true;
        return;
      }
      if (msg.type === "ok") {
        const entry = pending.get(msg.id);
        if (entry) {
          pending.delete(msg.id);
          entry.onOk?.(msg.value);
          entry.resolve(msg.value);
        }
      } else if (msg.type === "err") {
        const entry = pending.get(msg.id);
        if (entry) {
          pending.delete(msg.id);
          for (const cid of entry.channelIds) channels.delete(cid);
          entry.reject(msg.error ?? t("Error desconocido"));
        }
      } else if (msg.type === "chan") {
        const ch = channels.get(msg.id);
        if (ch && typeof ch.onmessage === "function") ch.onmessage(msg.data);
      } else if (msg.type === "event") {
        const set = listeners.get(msg.event);
        if (!set) return;
        const ev = { event: msg.event, payload: msg.payload };
        for (const fn of [...set]) fn(ev);
      }
    };

    socket.onclose = () => {
      helloSeen();
      if (ws !== socket) return;
      ws = null;
      clearTimeout(probeTimer);
      probeTimer = null;
      if ((!connectedOnce || isRetrying) && !denied && ++closedBeforeHello === UNREACHABLE_AFTER) onUnreachable();
      if (connectedOnce && !denied && !disposed) onLost(failures++);
      queue.length = 0;
      channels.clear();
      for (const [channel, [cmd]] of subscriptions) if (announces(cmd)) channel.onmessage?.({ kind: "disconnected" });
      for (const [id, entry] of pending) {
        pending.delete(id);
        entry.reject(new TransportClosedError(t("Conexión cerrada con capy-web")));
      }
      if (!disposed && !denied && !isResting) {
        clearTimeout(reconnectTimer);
        reconnectTimer = setTimeout(() => {
          reconnectTimer = null;
          ensureConnected();
        }, backoffMs);
        backoffMs = Math.min(backoffMs * 2, MAX_BACKOFF_MS);
      }
    };
  }

  function resubscribe() {
    for (const [cmd, args] of replay.values()) invoke(cmd, args).catch(() => {});
    for (const [channel, sub] of [...subscriptions]) {
      const [cmd, args] = sub;
      subscriptions.delete(channel);
      invoke(cmd, { ...args, events: channel })
        .then(() => announces(cmd) && channel.onmessage?.({ kind: "reconnected" }))
        .catch((e) => {
          // Cut again before the answer: keep it for the next connection. Only the server can
          // say the session is gone.
          if (e instanceof TransportClosedError) subscriptions.set(channel, sub);
          else if (announces(cmd)) channel.onmessage?.({ kind: "gone" });
        });
    }
  }

  function invoke(cmd, rawArgs) {
    ensureConnected();
    const id = nextReqId++;
    const args = {};
    let chanMap = null;
    const channelIds = [];

    if (rawArgs && typeof rawArgs === "object" && !Array.isArray(rawArgs) && !(rawArgs instanceof ArrayBuffer) && !ArrayBuffer.isView(rawArgs)) {
      for (const [key, value] of Object.entries(rawArgs)) {
        if (value instanceof WebChannel) {
          const cid = nextChanId++;
          channels.set(cid, value);
          channelIds.push(cid);
          if (!chanMap) chanMap = {};
          chanMap[key] = cid;
        } else if (value !== undefined) {
          args[key] = value;
        }
      }
    }

    const payload = { type: "invoke", id, cmd };
    if (Object.keys(args).length > 0) payload.args = args;
    if (chanMap) payload.channels = chanMap;

    const encoded = JSON.stringify(payload);
    if (cmd === "term_detach" || cmd === "term_kill") {
      for (const [channel, [, sub]] of subscriptions) {
        if (sub.id === args.id && (sub.host ?? null) === (args.host ?? null)) subscriptions.delete(channel);
      }
    }
    if (REPLAY.has(cmd)) replay.set(`${cmd}\u0000${args.host ?? ""}`, [cmd, args]);
    // Plugin samplers die with the connection (each tab is its own client): keep the live ones.
    if (cmd === "plugin_watch" || cmd === "plugin_unwatch") {
      const key = `plugin_watch\u0000${args.id}\u0000${args.key}\u0000${args.host ?? ""}`;
      if (cmd === "plugin_watch") replay.set(key, [cmd, args]);
      else replay.delete(key);
    }
    const events = rawArgs?.events;
    const again = events instanceof WebChannel ? RESUBSCRIBE[cmd] : null;
    const onOk = again ? (value) => subscriptions.set(events, again(args, value)) : null;
    return new Promise((resolve, reject) => {
      pending.set(id, { resolve, reject, channelIds, onOk });
      if (ws && ws.readyState === 1) {
        ws.send(encoded);
      } else {
        queue.push(encoded);
      }
    });
  }

  async function listen(event, handler) {
    ensureConnected();
    let set = listeners.get(event);
    if (!set) {
      set = new Set();
      listeners.set(event, set);
    }
    set.add(handler);
    return () => {
      set.delete(handler);
      if (set.size === 0) listeners.delete(event);
    };
  }

  function dispose() {
    disposed = true;
    clearTimeout(probeTimer);
    if (reconnectTimer) {
      clearTimeout(reconnectTimer);
      reconnectTimer = null;
    }
    if (ws) {
      const s = ws;
      ws = null;
      s.close();
    }
    pending.clear();
    channels.clear();
    subscriptions.clear();
    replay.clear();
    listeners.clear();
    queue.length = 0;
  }

  /** After a `denied`, tries again with what `token()` gives now (a token the user pasted). */
  function retry() {
    // One that still waits was opened with what the page had before.
    denied = true;
    if (ws) drop(ws);
    denied = false;
    isRetrying = true;
    isResting = false;
    closedBeforeHello = 0;
    clearTimeout(reconnectTimer);
    reconnectTimer = null;
    backoffMs = INITIAL_BACKOFF_MS;
    ensureConnected();
  }

  /**
   * The network is back or the page is seen again: connects now instead of when its turn comes. A
   * connection that was open may have died while the phone slept, without the browser knowing.
   */
  function wake(isOtherNetwork = false) {
    isResting = false;
    if (disposed || denied) return;
    if (ws?.readyState === 1) return probe(ws);
    if (ws) {
      // One that began with another network could wait for long; any other ends by its own time.
      const isClosing = ws.readyState > 1;
      if (!isOtherNetwork && !isClosing) return;
      drop(ws);
    }
    clearTimeout(reconnectTimer);
    reconnectTimer = null;
    backoffMs = INITIAL_BACKOFF_MS;
    ensureConnected();
  }

  /** The user left the page, which the browser may keep connected for minutes. `wake` comes back. */
  function rest() {
    isResting = true;
    clearTimeout(reconnectTimer);
    reconnectTimer = null;
    ws?.close();
  }

  function probe(socket) {
    if (probeTimer) return;
    invoke("app_info").catch(() => {});
    probeTimer = setTimeout(() => {
      probeTimer = null;
      if (ws === socket) drop(socket);
    }, PROBE_TIMEOUT_MS);
  }

  return { invoke, listen, dispose, connect: ensureConnected, retry, wake, rest };
}
