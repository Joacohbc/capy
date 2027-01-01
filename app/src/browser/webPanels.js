// Saved web panels: lines of `webPanels.list` in settings.json, `Name | address | options`.
// Options: `window` (the user's own browser, as an app window), `browser=<id>`, `profile=<name>`: one of
// capy's, or with `window` one of the user's (`Profile%201`: options are separated by spaces).

import { mergeAnswer, savedAnswer } from "@/questions/questions.js";
import { panels } from "@/layout/model.js";
import { isLocalHost, normalizeWebUrl } from "@/lib/webUrl.js";

export const CLEAN = "clean";
/** The session of an agent: temporary, and of one terminal only (`capy_core::browser::agent_profile`). */
export const isAgentProfile = (profile) => /^agent\.\d+$/.test(profile ?? "");

export const agentProfile = (terminal) => `agent.${terminal}`;

const isTemporary = (profile) => profile === CLEAN || isAgentProfile(profile);

export const DEFAULT_PROFILE = "default";

export const DEFAULT_WEB_PANELS = [
  "Google Translate | https://translate.google.com",
  "Gemini | https://gemini.google.com/app",
  // Claude's bot check does not let a headless browser through.
  "Claude | https://claude.ai | window",
];

const MAX_URL_LENGTH = 16 * 1024;

/** The same rule as `capy_core::browser::is_panel_url`: https, or http on this machine. */
export function panelUrl(raw) {
  const url = normalizeWebUrl(raw);
  if (!url || url.length > MAX_URL_LENGTH || url.includes("\\")) return null;
  const { protocol, hostname, username, password } = new URL(url);
  if (username || password) return null;
  return protocol === "https:" || isLocalHost(hostname) ? url : null;
}

/** Whether a panel address is a server of this machine. */
export const isLocalPanelUrl = (url) => isLocalHost(new URL(url).hostname);

export const isProfileName = (name) => /^[A-Za-z0-9_-]{1,40}$/.test(name);

function decoded(value) {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

export function parseWebPanel(line) {
  const [name, address, options = ""] = String(line).split("|").map((part) => part.trim());
  const url = panelUrl(address);
  if (!name || !url) return null;
  const panel = { name, url, window: false, browser: null, profile: null };
  for (const option of options.split(/[\s,]+/).filter(Boolean)) {
    const [key, value] = option.split("=");
    if (key === "window") panel.window = true;
    else if (key === "browser" && value) panel.browser = value;
    else if (key === "profile" && value) panel.profile = decoded(value);
  }
  if (!panel.window && !isProfileName(panel.profile ?? "")) panel.profile = null;
  return panel;
}

/** A name that fits in a line of the list, or "". */
export const cleanPanelName = (name) => String(name ?? "").replace(/[|\s]+/g, " ").trim().slice(0, 60);

/** The line that `parseWebPanel` reads back as `panel`. */
function webPanelLine({ name, url, window, browser, profile }) {
  const options = [window && "window", browser && `browser=${browser}`, profile && `profile=${encodeURIComponent(profile)}`].filter(Boolean);
  return [cleanPanelName(name), url.replaceAll("|", "%7C"), ...(options.length ? [options.join(" ")] : [])].join(" | ");
}

const isNamed = (line, name) => parseWebPanel(line)?.name === name;

/** The list with `panel` in the place of the one called `replaces`, or at the end. Other lines stay as written. */
export function withWebPanel(lines, panel, replaces = null) {
  const line = webPanelLine(panel);
  const at = replaces === null ? -1 : lines.findIndex((l) => isNamed(l, replaces));
  return at < 0 ? [...lines, line] : lines.with(at, line);
}

export const withoutWebPanel = (lines, name) => lines.filter((line) => !isNamed(line, name));

/** The valid panels, the first of each name. */
export function parseWebPanels(lines) {
  const seen = new Set();
  return lines.map(parseWebPanel).filter((p) => p && !seen.has(p.name) && seen.add(p.name));
}

/** A line of the list as a row to edit; `saved` is the line that stays while the row is not valid. */
export function panelRow(line) {
  const [name = "", url = "", options = ""] = String(line).split("|").map((part) => part.trim());
  const panel = parseWebPanel(line) ?? parseWebPanel(`x | https://x.y | ${options}`);
  return { name, url, window: panel.window, browser: panel.browser, profile: panel.profile, saved: line };
}

/**
 * Browser and profile choices of a saved web panel, as `{ value, label, hint }`. `own` are capy's
 * browsers (`browser_list`), `user` the user's (`web_browsers`); a choice that is gone stays listed.
 */
export function profileOptions({ window, browser, profile }, own, user, t) {
  const cleanName = t("Sesión limpia");
  const found = window
    ? user.flatMap((b) => b.profiles.map((p) => ({ value: profileKey(b.id, p.id), label: `${p.id === CLEAN ? cleanName : p.name} · ${b.name}`, hint: p.email || "" })))
    : own.flatMap((b) => profileChoices(b).map((p) => ({ value: profileKey(b.id, p), label: `${p === CLEAN ? cleanName : p} · ${b.name}` })));
  const options = [{ value: "", label: t("El último usado") }, ...found];
  const current = profileKey(browser, profile);
  if (current && !options.some((o) => o.value === current)) options.push({ value: current, label: [profile === CLEAN ? cleanName : profile, browser].filter(Boolean).join(" · ") });
  return options;
}

/** One value for a browser and a profile; "" for none. */
export const profileKey = (browser, profile) => (browser || profile ? `${browser ?? ""}/${profile ?? ""}` : "");

/** The browser and profile of a [`profileKey`], or of a name typed for a new profile of capy. */
export function profileFrom(key, browser = null) {
  if (!key) return { browser: null, profile: null };
  const at = key.indexOf("/");
  return at < 0 ? { browser, profile: key.trim() } : { browser: key.slice(0, at) || null, profile: key.slice(at + 1) || null };
}

/** What rows save: their lines, the line of each row, and what is wrong with it ("name" | "url" | "profile" | null). */
export function rowLines(rows) {
  const seen = new Set();
  const errors = rows.map((row) => {
    const name = cleanPanelName(row.name);
    if (!name || seen.has(name)) return "name";
    seen.add(name);
    if (!panelUrl(row.url)) return "url";
    return row.window || !row.profile || isProfileName(row.profile) ? null : "profile";
  });
  const saved = rows.map((row, i) => {
    if (errors[i]) return row.saved;
    const line = webPanelLine({ ...row, url: panelUrl(row.url) });
    // Untouched: kept as the user wrote it.
    return row.saved && JSON.stringify(parseWebPanel(row.saved)) === JSON.stringify(parseWebPanel(line)) ? row.saved : line;
  });
  return { errors, saved, lines: saved.filter(Boolean) };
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
 * JSON replacer for saved layouts. A clean session, one of an agent, or a copy that leaves for another machine
 * (`remote`), keeps only the site of a browser panel, not the page. What the editor of a question has
 * not given yet is of this window.
 */
export const savedPanels = (remote) => (key, value) => {
  if (key === "isSideFocused") return undefined;
  if (value?.type === "panel" && value.kind === "question" && value.state) return { ...value, state: savedAnswer(value.state) };
  if (value?.type !== "panel" || value.kind !== "browser" || !(remote || isTemporary(value.state?.profile))) return value;
  const { title: _t, held, ...state } = value.state ?? {};
  return { ...value, state: { ...state, url: siteOf(state.url), ...(held && !remote ? { held } : {}) } };
};

/**
 * Browser and question panels of a Space merged with its host's copy (`local` null: a Space new
 * here, `base` the last copy both had). See `mergeAnswer` for the questions. The browser ones
 * already here keep what they show; one the host added is `held` until the user loads it, because
 * it would open an address chosen by the host with this machine's sessions and network.
 */
export function holdRemotePanels(space, local, base = null) {
  const byId = (from) => new Map((from?.tabs ?? []).flatMap((tab) => panels(tab.tree)).map((p) => [p.id, p]));
  const [known, before] = [byId(local), byId(base)];
  const walk = (node) => {
    if (node.type !== "panel") return { ...node, a: walk(node.a), b: walk(node.b) };
    const mine = known.get(node.id);
    if (node.kind === "question" && mine?.kind === "question") return { ...node, state: mergeAnswer(mine.state, node.state, before.get(node.id)?.state) };
    if (node.kind !== "browser") return node;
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
