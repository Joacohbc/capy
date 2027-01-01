// Plugin host (.docs/plugins.md): loads trusted ES-module plugins and gives each one a `capy` API.
// Sections mount only while visible, and their timers stop when unmounted or the window hides.
import { isLocalPanelUrl, panelUrl } from "@/browser/webPanels.js";
import { hasFeature } from "@/lib/platform.js";
import { pluginUrl } from "@/plugins/url.js";
import { openUrl } from "@/lib/links.js";
import { invoke } from "@/lib/ipc.js";
import { listen } from "@/lib/ipc.js";
import * as kit from "@/plugins/kit.js";
import { getLang, t } from "@/lib/i18n.js";
import { parsePetSpec, parseStructure, parseTileset } from "@/pets/spec.js";

export const MAX_STORAGE_BYTES = 64 * 1024;
/** Same floor as `capy_rpc::poll::MIN_EVERY`: no watch samples faster. */
export const MIN_WATCH_MS = 1000;
const bus = new EventTarget();

/**
 * Wraps a poll so a tick is skipped while the previous run is still pending: a slow command
 * (`docker` on a busy SSH host) must never stack copies of itself every interval.
 */
export function nonOverlapping(fn, onError = () => {}) {
  let running = false;
  return () => {
    if (running) return Promise.resolve(false);
    running = true;
    return Promise.resolve()
      .then(fn)
      .catch(onError)
      .finally(() => { running = false; })
      .then(() => true);
  };
}

/** Plugins whose manifest says `"runsOn": "local"` read this machine even in an SSH space. */
export const pluginRunsLocal = (info) => info?.runsOn === "local";

/** Host a plugin's `exec`/`sys` calls go to: the active space's host unless it runs locally. */
export const pluginTargetHost = (info, activeHost) => (pluginRunsLocal(info) ? null : activeHost || null);

/**
 * Chip telling where a section's data comes from. Hidden (`null`) until some space is remote,
 * since everything is local before that. `host` is `null` for this machine.
 */
export function pluginSource(info, activeHost, anyRemote) {
  if (!anyRemote) return null;
  const host = pluginTargetHost(info, activeHost);
  return { host, remote: host !== null };
}

/**
 * Key that remounts a section when the machine it reads changes or that host (re)connects,
 * dropping the previous host's cached values and history.
 */
export function pluginMountKey(info, activeHost, statuses = {}) {
  const host = pluginTargetHost(info, activeHost);
  if (!host) return "local";
  return `${host}:${statuses[host] === "connected" ? "up" : "down"}`;
}

const isArgv = (v) => Array.isArray(v) && v.length > 0 && v.every((a) => typeof a === "string");

/**
 * Validates what a section asks `capy.watch` to sample: exactly one of `exec` (argv) or
 * `system` ("snapshot" | "ports"), an interval, and an optional `wake` command whose output
 * lines trigger an early sample (e.g. `docker events`).
 */
export function watchSpec(spec) {
  const exec = spec?.exec;
  const system = spec?.system;
  if (Boolean(exec) === Boolean(system)) throw new Error(t("watch: indica `exec` o `system`"));
  if (exec && !isArgv(exec)) throw new Error(t("watch: `exec` debe ser un argv"));
  if (system && !["snapshot", "ports"].includes(system)) throw new Error(t("watch: `system` debe ser «snapshot» o «ports»"));
  if (spec.wake != null && !isArgv(spec.wake)) throw new Error(t("watch: `wake` debe ser un argv"));
  const every = Math.max(MIN_WATCH_MS, Math.round(Number(spec.every) || 0));
  return { ...(exec ? { exec } : { system }), every, ...(spec.wake ? { wake: spec.wake } : {}) };
}

/** Where a pushed sample goes: one slot per host and subscription. */
export const pollSlot = (host, id, key) => `${host ?? ""}|${id}/${key}`;

/** Routes `plugin-poll` events to the section that subscribed. */
export function createPollRouter() {
  const slots = new Map();
  return {
    on(slot, cb) {
      slots.set(slot, cb);
      return () => { if (slots.get(slot) === cb) slots.delete(slot); };
    },
    dispatch(payload) {
      const cb = slots.get(`${payload?.host ?? ""}|${payload?.key}`);
      if (!cb) return;
      cb(payload.error != null ? { error: payload.error } : { value: payload.value });
    },
  };
}

const pollRouter = createPollRouter();
let pollListening = null;
const ensurePollListener = () => (pollListening ??= listen("plugin-poll", (ev) => pollRouter.dispatch(ev.payload)));

/** Quotes argv for a POSIX shell so terminals can run it without interpreting anything. */
export const shellQuote = (argv) => argv.map((a) => `'${String(a).replace(/'/g, "'\\''")}'`).join(" ");

export async function loadPlugins({ disabled = [], onError = () => {} } = {}) {
  if (!hasFeature("plugins")) return [];
  const infos = await invoke("plugins_list").catch((e) => { onError(String(e)); return []; });
  const loaded = [];
  for (const info of infos) {
    if (disabled.includes(info.id)) continue;
    // A plugin that only contributes pets has no code to run.
    if (!needsModule(info)) {
      loaded.push({ info, module: null });
      continue;
    }
    try {
      const module = await import(/* @vite-ignore */ pluginUrl(info.id, info.main));
      loaded.push({ info, module });
    } catch (e) {
      onError(`plugin ${info.id}: ${e?.message ?? e}`);
    }
  }
  return loaded;
}

export const needsModule = (info) => (info.contributes?.sidebar ?? []).length > 0;

/**
 * Pet kinds contributed by loaded plugins, keyed by `<plugin>/<pet>`. Invalid entries are
 * reported through `onError` and skipped.
 */
export function pluginPets(loaded, onError = () => {}) {
  const kinds = new Map();
  for (const { info } of loaded) {
    for (const raw of info.contributes?.pets ?? []) {
      const spec = parsePetSpec(raw, info.id, getLang());
      if (spec) kinds.set(spec.kind, spec);
      else onError(t("plugin {id}: mascota inválida «{pet}»", { id: info.id, pet: String(raw?.id ?? "?") }));
    }
  }
  return kinds;
}

/** Tilesets contributed by loaded plugins; invalid ones are reported through `onError` and skipped. */
export function pluginTilesets(loaded, onError = () => {}) {
  const sets = [];
  for (const { info } of loaded) {
    for (const raw of info.contributes?.tiles ?? []) {
      const set = parseTileset(raw, info.id, getLang());
      if (set) sets.push(set);
      else onError(t("plugin {id}: tileset inválido «{set}»", { id: info.id, set: String(raw?.id ?? "?") }));
    }
  }
  return sets;
}

/** Prebuilt structures contributed by loaded plugins; invalid ones are reported through `onError` and skipped. */
export function pluginStructures(loaded, onError = () => {}) {
  const list = [];
  for (const { info } of loaded) {
    for (const raw of info.contributes?.structures ?? []) {
      const structure = parseStructure(raw, info.id, getLang());
      if (structure) list.push(structure);
      else onError(t("plugin {id}: estructura inválida «{name}»", { id: info.id, name: String(raw?.id ?? "?") }));
    }
  }
  return list;
}

/** Sidebar sections contributed by loaded plugins, in manifest order. */
export const pluginSections = (loaded) =>
  [...loaded].sort((a, b) => (a.info.order ?? 100) - (b.info.order ?? 100) || a.info.id.localeCompare(b.info.id)).flatMap(({ info, module }) => (info.contributes?.sidebar ?? []).map((s) => ({ key: `${info.id}/${s.id}`, id: s.id, title: s.title, plugin: info, module })));

const BINDS = new Set(["local", "any", "ip"]);

/** What a plugin may ask the expose dialog for: a valid port and its bind, or null. */
export function exposeTarget(raw) {
  const port = raw?.port;
  if (!Number.isInteger(port) || port < 1 || port > 65535) return null;
  const bind = BINDS.has(raw.bind) ? raw.bind : null;
  const addr = typeof raw.addr === "string" && /^[0-9a-f.:]{2,45}$/i.test(raw.addr) ? raw.addr : null;
  return { port, bind, addr, name: typeof raw.name === "string" ? raw.name.slice(0, 64) : "" };
}

/**
 * Builds the API for one mounted section. `hooks` connects it to the app; `section` receives
 * header changes (badge, actions). Returns `{ api, dispose }`.
 */
export function createApi(info, hooks, section) {
  const timers = new Set();
  const has = (perm) => info.permissions.includes(perm);
  const storageKey = (key) => `capy.plugin.${info.id}.${key}`;

  function every(ms, fn) {
    const run = nonOverlapping(fn, (e) => console.warn(`[${info.id}]`, e));
    const timer = { ms, run, handle: null };
    const tick = () => { if (!document.hidden) run(); };
    timer.handle = setInterval(tick, Math.max(500, ms));
    tick();
    timers.add(timer);
    return () => { clearInterval(timer.handle); timers.delete(timer); };
  }

  const watches = new Set();

  /**
   * Subscribes to samples taken by the machine of the space (or this one, per `runsOn`), which
   * pushes them only when they change: `cb({ value })` or `cb({ error })`. Paused while the
   * window is hidden. Returns the unsubscribe function.
   */
  function watch(key, spec, cb) {
    const clean = watchSpec(spec);
    const host = pluginTargetHost(info, hooks.activeHost?.());
    const w = { active: false, off: null };
    w.start = () => {
      if (w.active || document.hidden) return;
      w.active = true;
      w.off = pollRouter.on(pollSlot(host, info.id, key), cb);
      ensurePollListener()
        .then(() => (w.active ? invoke("plugin_watch", { id: info.id, key, spec: clean, host }) : null))
        .catch((e) => cb({ error: String(e) }));
    };
    w.stop = () => {
      if (!w.active) return;
      w.active = false;
      w.off?.();
      invoke("plugin_unwatch", { id: info.id, key, host }).catch(() => {});
    };
    watches.add(w);
    w.start();
    return () => { w.stop(); watches.delete(w); };
  }

  const onVisible = () => {
    if (document.hidden) {
      for (const w of watches) w.stop();
      return;
    }
    for (const t of timers) t.run();
    for (const w of watches) w.start();
  };
  document.addEventListener("visibilitychange", onVisible);

  const api = {
    id: info.id,
    dir: info.dir,
    kit: { ...kit, ...kit.iconScope() },
    /** UI language ("es" | "en"); a change reloads the window, so it never changes while mounted. */
    lang: getLang(),
    /** Picks the plugin's own text for the UI language: capy.t(spanish, english). */
    t: (es, en = es) => (getLang() === "en" ? en : es),
    exec: (argv, { cwd = null } = {}) => invoke("plugin_exec", { id: info.id, argv, cwd, host: pluginTargetHost(info, hooks.activeHost?.()) }),
    system: {
      snapshot: () => invoke("sys_snapshot", { id: info.id, host: pluginTargetHost(info, hooks.activeHost?.()) }),
      ports: () => invoke("sys_ports", { id: info.id, host: pluginTargetHost(info, hooks.activeHost?.()) }),
    },
    openUrl: (url) => openUrl(url).catch((e) => hooks.notice(String(e))),
    /** Whether there is a dialog to open a page: on the desktop. */
    canOpenWebLauncher: () => hasFeature("desktopApps"),
    /** Opens the dialog to open a page (panel, window, or browser and profile), optionally with a link filled in. */
    openWebLauncher: (url = "") => (api.canOpenWebLauncher() ? hooks.openWebLauncher?.(url) : url && api.openUrl(url)),
    /**
     * Opens a page (`https`, or `http` on this machine) in a browser panel; desktop only. A
     * plugin that shows another machine cannot open this one's ports by mistake.
     */
    openPanel: (raw) => {
      const url = panelUrl(raw);
      return Boolean(url) && (!isLocalPanelUrl(url) || api.canOpenPanel()) && hooks.openWebPanel(url);
    },
    /** Whether `openPanel` can reach this plugin's ports: on the desktop and not on a remote machine. */
    canOpenPanel: () => api.canExpose(),
    /**
     * Ports of this machine can be exposed (Tailscale, Cloudflare): only on the desktop, and only
     * when the plugin's samples come from here, not from a remote space's machine.
     */
    canExpose: () => !!hooks.canExpose?.() && !pluginTargetHost(info, hooks.activeHost?.()),
    /** The local ports exposed now (`[{ port, kind, url, protected }]`); empty where it cannot. */
    exposedPorts: () => (api.canExpose() ? hooks.exposedPorts() : Promise.resolve([])),
    /** Opens the expose dialog for a local port: `{ port, bind?, addr?, name? }`. */
    openExpose: (raw) => {
      const target = exposeTarget(raw);
      if (!target || !api.canExpose()) return false;
      hooks.openExpose(target);
      return true;
    },
    terminal: {
      open: ({ argv, cwd = null, name = info.id }) => {
        if (!has("terminal")) throw new Error(t("el plugin {id} no declaró el permiso «terminal»", { id: info.id }));
        hooks.openTerminal({ command: shellQuote(argv), cwd, name });
      },
    },
    notice: (text) => hooks.notice(`${info.name || info.id}: ${text}`),
    /** Asks the user; resolves true when they accept. */
    confirm: (request) => hooks.confirm(request),
    every,
    watch,
    storage: {
      get(key, fallback = null) {
        try { const raw = localStorage.getItem(storageKey(key)); return raw == null ? fallback : JSON.parse(raw); } catch { return fallback; }
      },
      set(key, value) {
        const raw = JSON.stringify(value);
        if (raw.length > MAX_STORAGE_BYTES) throw new Error(t("storage: «{key}» supera {n} bytes", { key, n: MAX_STORAGE_BYTES }));
        localStorage.setItem(storageKey(key), raw);
      },
    },
    events: {
      on(name, fn) {
        const handler = (e) => fn(e.detail);
        bus.addEventListener(name, handler);
        return () => bus.removeEventListener(name, handler);
      },
      emit: (name, detail) => bus.dispatchEvent(new CustomEvent(name, { detail })),
    },
    section: {
      setBadge: (text) => section.setBadge(text == null ? "" : String(text)),
      setActions: (actions) => section.setActions(Array.isArray(actions) ? actions : []),
      /** "full" (expanded), "compact" (collapsed: one summary line) or "rail" (icon-only sidebar). */
      get mode() { return section.mode ?? "full"; },
      onMode: (fn) => section.onMode?.(fn) ?? (() => {}),
    },
  };

  function dispose() {
    for (const t of timers) clearInterval(t.handle);
    timers.clear();
    for (const w of watches) w.stop();
    watches.clear();
    document.removeEventListener("visibilitychange", onVisible);
  }
  return { api, dispose };
}
