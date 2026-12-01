// Plugin host (.docs/plugins.md): loads trusted ES-module plugins and gives each one a `capy` API.
// Sections mount only while visible, and their timers stop when unmounted or the window hides.
import { invoke } from "@tauri-apps/api/core";
import * as kit from "@/plugins/kit.js";
import { getLang, t } from "@/lib/i18n.js";

export const MAX_STORAGE_BYTES = 64 * 1024;
const bus = new EventTarget();

/** Quotes argv for a POSIX shell so terminals can run it without interpreting anything. */
export const shellQuote = (argv) => argv.map((a) => `'${String(a).replace(/'/g, "'\\''")}'`).join(" ");

export async function loadPlugins({ disabled = [], onError = () => {} } = {}) {
  const infos = await invoke("plugins_list").catch((e) => { onError(String(e)); return []; });
  const loaded = [];
  for (const info of infos) {
    if (disabled.includes(info.id)) continue;
    try {
      const module = await import(/* @vite-ignore */ `capy-plugin://${info.id}/${info.main}`);
      loaded.push({ info, module });
    } catch (e) {
      onError(`plugin ${info.id}: ${e?.message ?? e}`);
    }
  }
  return loaded;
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
    const timer = { ms, fn, handle: null };
    const tick = () => { if (!document.hidden) Promise.resolve().then(fn).catch((e) => console.warn(`[${info.id}]`, e)); };
    timer.handle = setInterval(tick, Math.max(500, ms));
    tick();
    timers.add(timer);
    return () => { clearInterval(timer.handle); timers.delete(timer); };
  }

  const onVisible = () => { if (!document.hidden) for (const t of timers) Promise.resolve().then(t.fn).catch(() => {}); };
  document.addEventListener("visibilitychange", onVisible);

  const api = {
    id: info.id,
    dir: info.dir,
    kit: { ...kit, ...kit.iconScope() },
    /** UI language ("es" | "en"); a change reloads the window, so it never changes while mounted. */
    lang: getLang(),
    /** Picks the plugin's own text for the UI language: capy.t(spanish, english). */
    t: (es, en = es) => (getLang() === "en" ? en : es),
    exec: (argv, { cwd = null } = {}) => invoke("plugin_exec", { id: info.id, argv, cwd }),
    system: {
      snapshot: () => invoke("sys_snapshot", { id: info.id }),
      ports: () => invoke("sys_ports", { id: info.id }),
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
