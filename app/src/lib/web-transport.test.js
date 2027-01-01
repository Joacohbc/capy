import { describe, expect, it, vi } from "vitest";
import { createWebTransport, decodeBinaryReply, PROBE_TIMEOUT_MS, WebChannel } from "@/lib/web-transport.js";
import { Channel, codeFromInput, deniedText, tokenFromInput, unwrapInvokeArgs } from "@/lib/ipc.js";

function makeFakeSocket() {
  const sent = [];
  const ws = {
    readyState: 0,
    binaryType: "",
    sent,
    onopen: null,
    onmessage: null,
    onclose: null,
    onerror: null,
    // The auth frame is kept apart (`auths`, in order with `log`) so tests can index invokes.
    auths: [],
    log: [],
    send(data) {
      this.log.push(data);
      if (JSON.parse(data).type === "auth") this.auths.push(JSON.parse(data));
      else sent.push(data);
    },
    close() {
      this.readyState = 3;
      this.onclose?.();
    },
    emitOpen() {
      this.readyState = 1;
      this.onopen?.();
    },
    emitText(obj) {
      this.onmessage?.({ data: JSON.stringify(obj) });
    },
    emitBinary(reqId, bytes) {
      const buf = new ArrayBuffer(4 + bytes.length);
      new DataView(buf).setUint32(0, reqId, true);
      new Uint8Array(buf, 4).set(bytes);
      this.onmessage?.({ data: buf });
    },
  };
  return ws;
}

describe("decodeBinaryReply", () => {
  it("extracts little-endian reqId and payload slice as ArrayBuffer", () => {
    const raw = new ArrayBuffer(7);
    new DataView(raw).setUint32(0, 42, true);
    new Uint8Array(raw, 4).set([0xde, 0xad, 0xbe]);

    const decoded = decodeBinaryReply(raw);
    expect(decoded.id).toBe(42);
    expect(decoded.payload).toBeInstanceOf(ArrayBuffer);
    expect(Array.from(new Uint8Array(decoded.payload))).toEqual([0xde, 0xad, 0xbe]);
  });

  it("returns null for frames shorter than the 4-byte header", () => {
    expect(decodeBinaryReply(new ArrayBuffer(3))).toBeNull();
  });
});

describe("createWebTransport", () => {
  it("queues invokes until open and resolves/rejects concurrent requests by id", async () => {
    const sockets = [];
    const transport = createWebTransport({
      url: () => "ws://127.0.0.1:7474/ws",
      createSocket: () => {
        const ws = makeFakeSocket();
        sockets.push(ws);
        return ws;
      },
    });

    const p1 = transport.invoke("config_read", { name: "settings" });
    const p2 = transport.invoke("file_read", { path: "/missing" });
    expect(sockets).toHaveLength(1);
    expect(sockets[0].sent).toHaveLength(0);

    sockets[0].emitOpen();
    expect(sockets[0].binaryType).toBe("arraybuffer");
    expect(sockets[0].sent).toHaveLength(2);

    const m1 = JSON.parse(sockets[0].sent[0]);
    const m2 = JSON.parse(sockets[0].sent[1]);
    expect(m1).toEqual({ type: "invoke", id: 1, cmd: "config_read", args: { name: "settings" } });
    expect(m2).toEqual({ type: "invoke", id: 2, cmd: "file_read", args: { path: "/missing" } });

    sockets[0].emitText({ type: "err", id: 2, error: "no existe" });
    sockets[0].emitText({ type: "ok", id: 1, value: "{}" });

    await expect(p1).resolves.toBe("{}");
    await expect(p2).rejects.toBe("no existe");
    transport.dispose();
  });

  it("delivers binary frames directly as ArrayBuffer without base64", async () => {
    const sockets = [];
    const transport = createWebTransport({
      url: () => "ws://127.0.0.1:7474/ws",
      createSocket: () => {
        const ws = makeFakeSocket();
        sockets.push(ws);
        return ws;
      },
    });

    const promise = transport.invoke("term_frame", { id: 7, full: true });
    sockets[0].emitOpen();
    const sent = JSON.parse(sockets[0].sent[0]);
    sockets[0].emitBinary(sent.id, [1, 2, 3, 4, 5]);

    const buf = await promise;
    expect(buf).toBeInstanceOf(ArrayBuffer);
    expect(Array.from(new Uint8Array(buf))).toEqual([1, 2, 3, 4, 5]);
    transport.dispose();
  });

  it("serializes Channel arguments and routes chan messages to onmessage", async () => {
    const sockets = [];
    const transport = createWebTransport({
      url: () => "ws://127.0.0.1:7474/ws",
      createSocket: () => {
        const ws = makeFakeSocket();
        sockets.push(ws);
        return ws;
      },
    });

    const received = [];
    const ch = new WebChannel();
    ch.onmessage = (msg) => received.push(msg);

    const p = transport.invoke("term_spawn", { cols: 80, rows: 24, events: ch });
    sockets[0].emitOpen();
    const sent = JSON.parse(sockets[0].sent[0]);
    expect(sent.channels).toEqual({ events: expect.any(Number) });
    expect(sent.args).toEqual({ cols: 80, rows: 24 });

    const chanId = sent.channels.events;
    sockets[0].emitText({ type: "ok", id: sent.id, value: { id: 9 } });
    await expect(p).resolves.toEqual({ id: 9 });

    sockets[0].emitText({ type: "chan", id: chanId, data: { kind: "dirty" } });
    sockets[0].emitText({ type: "chan", id: chanId, data: { kind: "title", title: "bash" } });
    expect(received).toEqual([{ kind: "dirty" }, { kind: "title", title: "bash" }]);
    transport.dispose();
  });

  it("dispatches broadcast events to listen() handlers and supports unlisten", async () => {
    const sockets = [];
    const transport = createWebTransport({
      url: () => "ws://127.0.0.1:7474/ws",
      createSocket: () => {
        const ws = makeFakeSocket();
        sockets.push(ws);
        return ws;
      },
    });

    const seen = [];
    const unlisten = await transport.listen("fs-changed", (e) => seen.push(e));
    sockets[0].emitOpen();
    sockets[0].emitText({ type: "event", event: "fs-changed", payload: "/tmp/a" });
    expect(seen).toEqual([{ event: "fs-changed", payload: "/tmp/a" }]);

    unlisten();
    sockets[0].emitText({ type: "event", event: "fs-changed", payload: "/tmp/b" });
    expect(seen).toHaveLength(1);
    transport.dispose();
  });

  it("rejects in-flight invokes on disconnect and reconnects with backoff", async () => {
    vi.useFakeTimers();
    try {
      const sockets = [];
      const transport = createWebTransport({
        url: () => "ws://127.0.0.1:7474/ws",
        createSocket: () => {
          const ws = makeFakeSocket();
          sockets.push(ws);
          return ws;
        },
      });

      const p = transport.invoke("term_list");
      sockets[0].emitOpen();
      sockets[0].close();

      await expect(p).rejects.toThrow(/conexión cerrada/i);
      expect(sockets).toHaveLength(1);

      // Calls made while the reconnect waits only queue: the backoff holds.
      const queued = transport.invoke("term_list");
      expect(sockets).toHaveLength(1);
      vi.advanceTimersByTime(300);
      expect(sockets).toHaveLength(2);
      sockets[1].emitOpen();
      expect(sockets[1].auths).toHaveLength(1);
      expect(sockets[1].log[0]).toContain('"type":"auth"');
      expect(JSON.parse(sockets[1].sent[0]).cmd).toBe("term_list");
      sockets[1].emitText({ type: "ok", id: JSON.parse(sockets[1].sent[0]).id, value: [] });
      await expect(queued).resolves.toEqual([]);
      transport.dispose();
    } finally {
      vi.useRealTimers();
    }
  });

  it("clears channel entries when an invoke errors or the socket closes", async () => {
    const sockets = [];
    const transport = createWebTransport({
      url: () => "ws://127.0.0.1:7474/ws",
      createSocket: () => {
        const ws = makeFakeSocket();
        sockets.push(ws);
        return ws;
      },
    });

    const received = [];
    const ch = new WebChannel();
    ch.onmessage = (m) => received.push(m);

    const p = transport.invoke("term_attach", { id: 99, events: ch });
    sockets[0].emitOpen();
    const sent = JSON.parse(sockets[0].sent[0]);
    sockets[0].emitText({ type: "err", id: sent.id, error: "no existe" });
    await expect(p).rejects.toBe("no existe");

    sockets[0].emitText({ type: "chan", id: sent.channels.events, data: { kind: "dirty" } });
    expect(received).toEqual([]);
    transport.dispose();
  });
});

describe("unwrapInvokeArgs", () => {
  it("preserves Uint8Array, ArrayBuffer and Arrays without mangling them", () => {
    const u8 = new Uint8Array([1, 2, 3]);
    const ab = new ArrayBuffer(4);
    const arr = [1, 2];
    expect(unwrapInvokeArgs(u8)).toBe(u8);
    expect(unwrapInvokeArgs(ab)).toBe(ab);
    expect(unwrapInvokeArgs(arr)).toBe(arr);

    const ch = new Channel();
    const out = unwrapInvokeArgs({ id: 1, events: ch });
    expect(out.id).toBe(1);
    expect(out.events).toBe(ch._inner);
  });
});

describe("reconnection", () => {
  function setup() {
    vi.useFakeTimers();
    const sockets = [];
    const hellos = [];
    const transport = createWebTransport({
      url: () => "ws://127.0.0.1:7474/ws",
      createSocket: () => {
        const ws = makeFakeSocket();
        sockets.push(ws);
        return ws;
      },
      onHello: (h) => hellos.push(h),
    });
    return { sockets, hellos, transport };
  }
  const hello = { type: "hello", webProtocolVersion: 1, features: {} };
  const last = (ws) => JSON.parse(ws.sent[ws.sent.length - 1]);

  it("passes every hello to onHello", () => {
    const { sockets, hellos, transport } = setup();
    transport.connect();
    sockets[0].emitOpen();
    sockets[0].emitText(hello);
    expect(hellos).toEqual([hello]);
    transport.dispose();
    vi.useRealTimers();
  });

  it("tells open terminal channels the link dropped and re-attaches them on the new socket", async () => {
    const { sockets, transport } = setup();
    const ch = new WebChannel();
    const seen = [];
    ch.onmessage = (m) => seen.push(m);
    const spawned = transport.invoke("term_spawn", { host: null, cols: 80, rows: 24, events: ch });
    sockets[0].emitOpen();
    sockets[0].emitText(hello);
    sockets[0].emitText({ type: "ok", id: 1, value: { id: 42 } });
    await spawned;

    sockets[0].close();
    expect(seen).toEqual([{ kind: "disconnected" }]);
    vi.advanceTimersByTime(300);
    sockets[1].emitOpen();
    sockets[1].emitText(hello);
    const attach = last(sockets[1]);
    expect(attach.cmd).toBe("term_attach");
    expect(attach.args).toEqual({ host: null, id: 42 });
    expect(Object.keys(attach.channels)).toEqual(["events"]);

    sockets[1].emitText({ type: "chan", id: attach.channels.events, data: { kind: "dirty" } });
    sockets[1].emitText({ type: "ok", id: attach.id, value: { id: 42 } });
    await Promise.resolve();
    await Promise.resolve();
    expect(seen).toEqual([{ kind: "disconnected" }, { kind: "dirty" }, { kind: "reconnected" }]);
    transport.dispose();
    vi.useRealTimers();
  });

  it("does not re-attach a terminal that was detached or killed", async () => {
    const { sockets, transport } = setup();
    const ch = new WebChannel();
    const attached = transport.invoke("term_attach", { id: 7, events: ch });
    sockets[0].emitOpen();
    sockets[0].emitText(hello);
    sockets[0].emitText({ type: "ok", id: 1, value: { id: 7 } });
    await attached;
    transport.invoke("term_kill", { id: 7 }).catch(() => {});

    sockets[0].close();
    vi.advanceTimersByTime(300);
    sockets[1].emitOpen();
    sockets[1].emitText(hello);
    expect(sockets[1].sent.map((m) => JSON.parse(m).cmd)).not.toContain("term_attach");
    transport.dispose();
    vi.useRealTimers();
  });

  it("a channel whose session is gone is told so", async () => {
    const { sockets, transport } = setup();
    const ch = new WebChannel();
    const seen = [];
    ch.onmessage = (m) => seen.push(m);
    const attached = transport.invoke("term_attach", { id: 9, events: ch });
    sockets[0].emitOpen();
    sockets[0].emitText(hello);
    sockets[0].emitText({ type: "ok", id: 1, value: { id: 9 } });
    await attached;
    sockets[0].close();
    vi.advanceTimersByTime(300);
    sockets[1].emitOpen();
    sockets[1].emitText(hello);
    sockets[1].emitText({ type: "err", id: last(sockets[1]).id, error: "sesión desconocida" });
    await Promise.resolve();
    await Promise.resolve();
    expect(seen).toEqual([{ kind: "disconnected" }, { kind: "gone" }]);
    transport.dispose();
    vi.useRealTimers();
  });
});

describe("replay after reconnect", () => {
  it("sends the last watch set of each host again, once", () => {
    vi.useFakeTimers();
    const sockets = [];
    const transport = createWebTransport({
      url: () => "ws://x/ws",
      createSocket: () => {
        const ws = makeFakeSocket();
        sockets.push(ws);
        return ws;
      },
    });
    const hello = { type: "hello", webProtocolVersion: 1, features: {} };
    transport.invoke("fs_watch", { dirs: ["/a"] }).catch(() => {});
    transport.invoke("fs_watch", { dirs: ["/b"] }).catch(() => {});
    transport.invoke("git_watch", { roots: ["/r"], host: null }).catch(() => {});
    const back = vi.fn();
    transport.listen("connection-back", back);
    sockets[0].emitOpen();
    sockets[0].emitText(hello);
    expect(back).not.toHaveBeenCalled();
    sockets[0].close();
    vi.advanceTimersByTime(300);
    sockets[1].emitOpen();
    sockets[1].emitText(hello);
    expect(back).toHaveBeenCalledTimes(1);
    const sent = sockets[1].sent.map((m) => JSON.parse(m));
    expect(sent.map((m) => [m.cmd, m.args])).toEqual([
      ["fs_watch", { dirs: ["/b"] }],
      ["git_watch", { roots: ["/r"], host: null }],
    ]);
    transport.dispose();
    vi.useRealTimers();
  });
});

describe("authentication and lifecycle", () => {
  function setup(extra = {}) {
    vi.useFakeTimers();
    const sockets = [];
    const transport = createWebTransport({
      url: () => "ws://x/ws",
      createSocket: () => {
        const ws = makeFakeSocket();
        sockets.push(ws);
        return ws;
      },
      ...extra,
    });
    return { sockets, transport };
  }
  const hello = { type: "hello", webProtocolVersion: 1, features: {} };

  it("sends the token before anything else and stops for good when denied", () => {
    const denied = vi.fn();
    const { sockets, transport } = setup({ token: () => "secret", onDenied: denied });
    transport.invoke("term_list").catch(() => {});
    sockets[0].emitOpen();
    expect(JSON.parse(sockets[0].log[0])).toEqual({ type: "auth", token: "secret" });
    sockets[0].emitText({ type: "denied" });
    sockets[0].close();
    vi.advanceTimersByTime(10_000);
    expect(denied).toHaveBeenCalledOnce();
    expect(sockets).toHaveLength(1);
    transport.dispose();
    vi.useRealTimers();
  });

  it("tells a URL that lost its #token on a Cloudflare login apart from a wrong token", () => {
    expect(deniedText(false)).toContain("Cloudflare");
    expect(deniedText(true, "expired")).toContain("venció");
    expect(deniedText(true)).not.toContain("Cloudflare");
  });

  it("takes the token from a pasted URL or the bare token", () => {
    const tok = "a".repeat(64);
    expect(tokenFromInput(`https://x.trycloudflare.com/#token=${tok}`)).toBe(tok);
    expect(tokenFromInput(`  http://127.0.0.1:7474/#token=${tok}\n`)).toBe(tok);
    expect(tokenFromInput(`https://x.example.com/?token=${tok}&a=1`)).toBe(tok);
    expect(tokenFromInput(tok)).toBe(tok);
    expect(codeFromInput("https://x.example.com/#otk=abc123")).toBe("abc123");
    for (const bad of ["abc123", "https://x.example.com/#otk=", "https://x.example.com/#otk=a/b", `https://x.example.com/#token=${tok}`, null]) expect(codeFromInput(bad), String(bad)).toBe(null);
    for (const bad of ["", "   ", "https://x.example.com/", "two words", "https://x.example.com/#token=%E0%A4%A", null]) expect(tokenFromInput(bad), String(bad)).toBe(null);
  });

  it("tries again after a denial with the token it has now", () => {
    let current = "wrong";
    const denied = vi.fn();
    const { sockets, transport } = setup({ token: () => current, onDenied: denied });
    transport.invoke("term_list").catch(() => {});
    sockets[0].emitOpen();
    sockets[0].emitText({ type: "denied" });
    sockets[0].close();
    vi.advanceTimersByTime(10_000);
    expect(sockets).toHaveLength(1);
    current = "pasted";
    transport.retry();
    expect(sockets).toHaveLength(2);
    sockets[1].emitOpen();
    expect(JSON.parse(sockets[1].log[0])).toEqual({ type: "auth", token: "pasted" });
    transport.dispose();
    vi.useRealTimers();
  });

  it("drops a connection left pending without a hello and reports it unreachable", () => {
    const unreachable = vi.fn();
    const { sockets, transport } = setup({ token: () => "t", onUnreachable: unreachable });
    transport.invoke("term_list").catch(() => {});
    expect(sockets).toHaveLength(1);
    for (let i = 0; i < 6; i++) vi.advanceTimersByTime(60_000);
    expect(sockets.length).toBeGreaterThan(1);
    expect(sockets[0].readyState).toBe(3);
    expect(unreachable).toHaveBeenCalledOnce();
    transport.dispose();
    vi.useRealTimers();
  });

  it("keeps a connection that got its hello past the timeout", () => {
    const { sockets, transport } = setup({ token: () => "t" });
    transport.invoke("term_list").catch(() => {});
    sockets[0].emitOpen();
    sockets[0].emitText({ type: "hello", features: [] });
    vi.advanceTimersByTime(60_000);
    expect(sockets).toHaveLength(1);
    expect(sockets[0].readyState).toBe(1);
    transport.dispose();
    vi.useRealTimers();
  });

  it("says capy-web is unreachable after repeated failed first connections, once", () => {
    const unreachable = vi.fn();
    const { sockets, transport } = setup({ token: () => "t", onUnreachable: unreachable });
    transport.invoke("term_list").catch(() => {});
    for (let i = 0; i < 5; i++) {
      sockets.at(-1).close();
      vi.advanceTimersByTime(60_000);
    }
    expect(unreachable).toHaveBeenCalledOnce();
    transport.dispose();
    vi.useRealTimers();
  });

  it("uses at once what was pasted while another attempt was waiting", () => {
    let current = "wrong";
    const { sockets, transport } = setup({ token: () => current });
    transport.connect();
    sockets[0].emitOpen();
    current = "right";
    transport.retry();
    expect(sockets).toHaveLength(2);
    sockets[1].emitOpen();
    expect(JSON.parse(sockets[1].log[0]).token).toBe("right");
    vi.advanceTimersByTime(1000);
    expect(sockets).toHaveLength(2);
    transport.dispose();
    vi.useRealTimers();
  });

  it("tells it also to a page that was connected, was turned away and tries again", () => {
    const unreachable = vi.fn();
    const { sockets, transport } = setup({ token: () => "t", onUnreachable: unreachable });
    transport.connect();
    sockets[0].emitOpen();
    sockets[0].emitText({ type: "hello", features: [] });
    sockets[0].emitText({ type: "denied", reason: "revoked" });
    transport.retry();
    for (let i = 0; i < 5; i++) {
      sockets.at(-1).close();
      vi.advanceTimersByTime(60_000);
    }
    expect(unreachable).toHaveBeenCalledOnce();
    transport.dispose();
    vi.useRealTimers();
  });

  const connected = (options) => {
    const made = setup({ token: () => "t", ...options });
    made.transport.connect();
    made.sockets[0].emitOpen();
    made.sockets[0].emitText({ type: "hello", features: [] });
    return made;
  };

  it("tells each failure since it was connected, and starts again", () => {
    const onLost = vi.fn();
    const { sockets, transport } = connected({ onLost });
    for (let i = 0; i < 3; i++) {
      sockets.at(-1).close();
      vi.advanceTimersByTime(6000);
    }
    expect(onLost.mock.calls).toEqual([[0], [1], [2]]);
    sockets.at(-1).emitOpen();
    sockets.at(-1).emitText({ type: "hello", features: [] });
    sockets.at(-1).close();
    expect(onLost).toHaveBeenLastCalledWith(0);
    transport.dispose();
    vi.useRealTimers();
  });

  it("connects at once when it wakes up, without waiting for its turn", () => {
    const { sockets, transport } = connected();
    sockets[0].close();
    transport.wake();
    transport.wake();
    expect(sockets).toHaveLength(2);
    vi.advanceTimersByTime(1000);
    expect(sockets).toHaveLength(2);
    transport.dispose();
    vi.useRealTimers();
  });

  it("leaves with the page, and comes back at once although the browser still closes the last one", () => {
    const { sockets, transport } = connected();
    sockets[0].close = vi.fn(() => (sockets[0].readyState = 2));
    transport.invoke("screen_tell", { screen: { width: 390 } }).catch(() => {});
    transport.rest();
    expect(sockets[0].close).toHaveBeenCalled();
    sockets[0].onclose();
    transport.invoke("app_info").catch(() => {});
    vi.advanceTimersByTime(60_000);
    expect(sockets).toHaveLength(1);
    transport.wake();
    expect(sockets).toHaveLength(2);
    transport.dispose();
    vi.useRealTimers();
  });

  it("drops a connection that died asleep, and keeps one that answers", () => {
    const { sockets, transport } = connected();
    transport.wake();
    sockets[0].emitText({ type: "ok", id: JSON.parse(sockets[0].sent.at(-1)).id, value: {} });
    vi.advanceTimersByTime(PROBE_TIMEOUT_MS + 1000);
    expect(sockets).toHaveLength(1);
    // One that just answered can die a moment later.
    transport.wake();
    sockets[0].emitText({ type: "ok", id: JSON.parse(sockets[0].sent.at(-1)).id, value: {} });
    vi.advanceTimersByTime(1000);
    transport.wake();
    vi.advanceTimersByTime(PROBE_TIMEOUT_MS + 1000);
    expect(sockets).toHaveLength(2);
    transport.dispose();
    vi.useRealTimers();
  });

  it("does not wait for an attempt that began with the network of before", () => {
    const { sockets, transport } = connected();
    sockets[0].close();
    vi.advanceTimersByTime(300);
    expect(sockets).toHaveLength(2);
    transport.wake();
    expect(sockets).toHaveLength(2);
    transport.wake(true);
    expect(sockets).toHaveLength(3);
    // A slow one gets its time, however many times the page is seen.
    vi.advanceTimersByTime(4000);
    transport.wake();
    expect(sockets).toHaveLength(3);
    transport.dispose();
    vi.useRealTimers();
  });

  it("signs in with a one-time code when that is what it has", () => {
    const { sockets, transport } = setup({ token: () => ({ otk: "c0de" }) });
    transport.invoke("term_list").catch(() => {});
    sockets[0].emitOpen();
    expect(JSON.parse(sockets[0].log[0])).toEqual({ type: "auth", otk: "c0de" });
    transport.dispose();
    vi.useRealTimers();
  });

  it("keeps a terminal subscribed when the link drops again during its re-attach", async () => {
    const { sockets, transport } = setup();
    const ch = new WebChannel();
    const seen = [];
    ch.onmessage = (m) => seen.push(m.kind);
    const attached = transport.invoke("term_attach", { id: 3, events: ch });
    sockets[0].emitOpen();
    sockets[0].emitText(hello);
    sockets[0].emitText({ type: "ok", id: 1, value: { id: 3 } });
    await attached;
    sockets[0].close();
    vi.advanceTimersByTime(300);
    sockets[1].emitOpen();
    sockets[1].emitText(hello);
    sockets[1].close();
    await Promise.resolve();
    await Promise.resolve();
    expect(seen).not.toContain("gone");
    vi.advanceTimersByTime(1000);
    sockets[2].emitOpen();
    sockets[2].emitText(hello);
    expect(sockets[2].sent.map((m) => JSON.parse(m).cmd)).toContain("term_attach");
    transport.dispose();
    vi.useRealTimers();
  });

  it("does not send terminal lifecycle messages to the agents channel", async () => {
    const { sockets, transport } = setup();
    const ch = new WebChannel();
    const seen = [];
    ch.onmessage = (m) => seen.push(m);
    const listening = transport.invoke("agents_listen", { events: ch });
    sockets[0].emitOpen();
    sockets[0].emitText(hello);
    sockets[0].emitText({ type: "ok", id: 1, value: null });
    await listening;
    sockets[0].close();
    vi.advanceTimersByTime(300);
    sockets[1].emitOpen();
    sockets[1].emitText(hello);
    const again = JSON.parse(sockets[1].sent.find((m) => JSON.parse(m).cmd === "agents_listen"));
    sockets[1].emitText({ type: "ok", id: again.id, value: null });
    await Promise.resolve();
    await Promise.resolve();
    expect(seen).toEqual([]);
    transport.dispose();
    vi.useRealTimers();
  });
});

describe("plugin samplers across reconnects", () => {
  it("subscribes every live plugin_watch again, but not the ones undone", () => {
    vi.useFakeTimers();
    const sockets = [];
    const transport = createWebTransport({
      url: () => "ws://x/ws",
      createSocket: () => {
        const ws = makeFakeSocket();
        sockets.push(ws);
        return ws;
      },
    });
    const hello = { type: "hello", webProtocolVersion: 1, features: {} };
    transport.invoke("plugin_watch", { id: "system-monitor", key: "snap", spec: { system: "snapshot", every: 2000 } }).catch(() => {});
    transport.invoke("plugin_watch", { id: "ports-monitor", key: "ports", spec: { system: "ports", every: 2000 } }).catch(() => {});
    transport.invoke("plugin_unwatch", { id: "ports-monitor", key: "ports" }).catch(() => {});
    sockets[0].emitOpen();
    sockets[0].emitText(hello);
    sockets[0].close();
    vi.advanceTimersByTime(300);
    sockets[1].emitOpen();
    sockets[1].emitText(hello);
    const again = sockets[1].sent.map((m) => JSON.parse(m)).filter((m) => m.cmd === "plugin_watch");
    expect(again.map((m) => m.args.id)).toEqual(["system-monitor"]);
    transport.dispose();
    vi.useRealTimers();
  });
});
