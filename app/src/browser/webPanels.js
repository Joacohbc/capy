// Saved web panels: lines of `webPanels.list` in settings.json, `Name | address | options`.
// Options: `window` (the user's own browser, as an app window), `browser=<id>`, `profile=<name>`.

import { panels } from "@/layout/model.js";
import { normalizeWebUrl } from "@/lib/webUrl.js";

export const CLEAN = "clean";
export const DEFAULT_PROFILE = "default";

export const DEFAULT_WEB_PANELS = [
  "Google Translate | https://translate.google.com",
  "Google Lens | https://lens.google.com",
  "Gemini | https://gemini.google.com/app",
  // Claude's bot check does not let a headless browser through.
  "Claude | https://claude.ai | window",
];

const MAX_URL_LENGTH = 16 * 1024;
const LOCAL_HOST = /^(localhost|127\.\d+\.\d+\.\d+|\[::1\])$/;

/** The same rule as `capy_core::browser::is_panel_url`: https, or http on this machine. */
export function panelUrl(raw) {
  const url = normalizeWebUrl(raw);
  if (!url || url.length > MAX_URL_LENGTH) return null;
  const { protocol, hostname, username, password } = new URL(url);
  if (username || password) return null;
  return protocol === "https:" || LOCAL_HOST.test(hostname) ? url : null;
}

/** Whether a panel address is a server of this machine. */
export const isLocalPanelUrl = (url) => LOCAL_HOST.test(new URL(url).hostname);

export const isProfileName = (name) => /^[A-Za-z0-9_-]{1,40}$/.test(name);

export function parseWebPanel(line) {
  const [name, address, options = ""] = String(line).split("|").map((part) => part.trim());
  const url = panelUrl(address);
  if (!name || !url) return null;
  const panel = { name, url, window: false, browser: null, profile: null };
  for (const option of options.split(/[\s,]+/).filter(Boolean)) {
    const [key, value] = option.split("=");
    if (key === "window") panel.window = true;
    else if (key === "browser" && value) panel.browser = value;
    else if (key === "profile" && isProfileName(value ?? "")) panel.profile = value;
  }
  return panel;
}

/** The valid panels, the first of each name. */
export function parseWebPanels(lines) {
  const seen = new Set();
  return lines.map(parseWebPanel).filter((p) => p && !seen.has(p.name) && seen.add(p.name));
}

/** Lines that open nothing: not `Name | address`, an address a panel cannot open or a repeated name. */
export function ignoredWebPanels(lines) {
  const seen = new Set();
  return lines.filter((line) => {
    const name = parseWebPanel(line)?.name;
    return !name || seen.has(name) || !seen.add(name);
  });
}

/**
 * Browser and profile for a new panel: what it asks for, else the last ones used, else the first
 * browser. A clean session is a choice for one panel, never what the next ones inherit.
 */
export function panelBrowser(browsers, wanted, last) {
  const browser = [wanted?.browser, last?.browser].map((id) => browsers.find((b) => b.id === id)).find(Boolean) ?? browsers[0];
  if (!browser) return null;
  const profile = wanted?.profile ?? (last?.profile && last.profile !== CLEAN && isProfileName(last.profile) ? last.profile : DEFAULT_PROFILE);
  return { browser: browser.id, profile };
}

/** Profiles to offer for a browser: the default one, the ones in use and the clean session. */
export const profileChoices = (browser, current = null) => [...new Set([DEFAULT_PROFILE, ...(browser?.profiles ?? []), ...(current && current !== CLEAN ? [current] : []), CLEAN])];

/** Only the site: an address may carry tokens, searches or private document ids. */
function siteOf(url) {
  try {
    return `${new URL(url).origin}/`;
  } catch {
    return "";
  }
}

/**
 * JSON replacer for saved layouts. A clean session, or a copy that leaves for another machine
 * (`remote`), keeps only the site of a browser panel, not the page.
 */
export const savedPanels = (remote) => (_key, value) => {
  if (value?.type !== "panel" || value.kind !== "browser" || !(remote || value.state?.profile === CLEAN)) return value;
  const { title: _t, held, ...state } = value.state ?? {};
  return { ...value, state: { ...state, url: siteOf(state.url), ...(held && !remote ? { held } : {}) } };
};

/**
 * Browser panels of a Space merged with its host's copy (`local` null: a Space new here). The ones
 * already here keep what they show; one the host added is `held` until the user loads it, because
 * it would open an address chosen by the host with this machine's sessions and network.
 */
export function holdRemotePanels(space, local) {
  const known = new Map((local?.tabs ?? []).flatMap((tab) => panels(tab.tree)).map((p) => [p.id, p]));
  const walk = (node) => {
    if (node.type !== "panel") return { ...node, a: walk(node.a), b: walk(node.b) };
    if (node.kind !== "browser") return node;
    const mine = known.get(node.id);
    if (mine?.kind === "browser") return { ...node, state: mine.state };
    return space.host ? { ...node, state: { ...node.state, held: true } } : node;
  };
  return { ...space, tabs: space.tabs.map((tab) => ({ ...tab, tree: walk(tab.tree) })) };
}

/** Calls `fn` at once and then at most every `ms`, with the last value; `flush` sends one waiting. */
export function atMostEvery(ms, fn) {
  let timer = 0;
  let waiting = null;
  const send = () => {
    timer = 0;
    if (!waiting) return;
    const [value] = waiting;
    waiting = null;
    timer = setTimeout(send, ms);
    fn(value);
  };
  return {
    push(value) {
      waiting = [value];
      if (!timer) send();
    },
    drop: () => (waiting = null),
    flush() {
      clearTimeout(timer);
      send();
      clearTimeout(timer);
      timer = 0;
    },
  };
}

/** What the panel's header shows: the page's title, or its host while there is none. */
export function panelTitle(state) {
  if (state.title) return state.title;
  try {
    return new URL(state.url).host;
  } catch {
    return "";
  }
}
