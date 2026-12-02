// Plugin host (.docs/plugins.md): loads trusted ES-module plugins and gives each one a `capy` API.
// Sections mount only while visible, and their timers stop when unmounted or the window hides.
import { invoke } from "@tauri-apps/api/core";
import * as kit from "@/plugins/kit.js";
import { getLang, t } from "@/lib/i18n.js";
import { parsePetSpec, parseStructure, parseTileset } from "@/pets/spec.js";

export const MAX_STORAGE_BYTES = 64 * 1024;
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

/** Quotes argv for a POSIX shell so terminals can run it without interpreting anything. */
export const shellQuote = (argv) => argv.map((a) => `'${String(a).replace(/'/g, "'\\''")}'`).join(" ");

export async function loadPlugins({ disabled = [], onError = () => {} } = {}) {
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
      const module = await import(/* @vite-ignore */ `capy-plugin://${info.id}/${info.main}`);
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

  const onVisible = () => { if (!document.hidden) for (const t of timers) t.run(); };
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
    openUrl: (url) => invoke("open_url", { url }).catch((e) => hooks.notice(String(e))),
    /** Opens the web launcher dialog (browser and profile picker), optionally with a link filled in. */
    openWebLauncher: (url = "") => hooks.openWebLauncher?.(url),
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
    document.removeEventListener("visibilitychange", onVisible);
  }
  return { api, dispose };
}
