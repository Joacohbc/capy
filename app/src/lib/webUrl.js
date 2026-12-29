// Turns what the user typed or pasted into an http(s) URL: local hosts and host:port get http,
// everything else https.
const LOCAL_HOST = /^(localhost|127\.\d+\.\d+\.\d+|0\.0\.0\.0|\[::1\])(:\d+)?(\/|$)/i;
const HOST_PORT = /^[a-z0-9.-]+:\d+(\/|$)/i;

/** Clipboard text that is worth offering as the link to open. */
export const CLIPBOARD_URL = /^(https?:\/\/\S+|(?:localhost|127\.\d+\.\d+\.\d+)(?::\d+)?(?:\/\S*)?)$/i;

export function normalizeWebUrl(raw) {
  const text = String(raw ?? "").trim();
  if (!text || /\s/.test(text)) return null;
  const scheme = LOCAL_HOST.test(text) || HOST_PORT.test(text) ? "http://" : "https://";
  const candidate = /^[a-z][a-z0-9+.-]*:\/\//i.test(text) ? text : scheme + text;
  try {
    const parsed = new URL(candidate);
    if ((parsed.protocol !== "http:" && parsed.protocol !== "https:") || !parsed.hostname) return null;
    return parsed.toString();
  } catch {
    return null;
  }
}

const MAX_REMEMBERED_HOSTS = 200;

/** The domain a launcher choice is remembered for: the host name without `www.`, or null. */
export function webHost(url) {
  const normalized = normalizeWebUrl(url);
  if (!normalized) return null;
  return new URL(normalized).hostname.toLowerCase().replace(/^www\./, "");
}

/** The browser and profile last used for this URL's domain, or null. */
export function choiceFor(memory, url) {
  const host = webHost(url);
  const choice = host && memory?.[host];
  return choice && typeof choice.browser === "string" && typeof choice.profile === "string" ? choice : null;
}

/**
 * Browser and profile to open a link without asking: the ones its domain last used, else the last
 * ones picked in the launcher, else the first browser's own default profile. Never a clean session:
 * without asking, it has to be one where the user may be signed in.
 */
export function habitualChoice(browsers, memory, last, url) {
  for (const choice of [choiceFor(memory, url), last]) {
    const browser = browsers.find((b) => b.id === choice?.browser);
    if (choice?.profile !== "clean" && browser?.profiles.some((p) => p.id === choice.profile)) return { browser: browser.id, profile: choice.profile };
  }
  const browser = browsers.find((b) => b.id === last?.browser) ?? browsers[0];
  const profile = browser?.profiles.find((p) => p.id === "Default") ?? browser?.profiles.find((p) => p.id !== "clean");
  return profile ? { browser: browser.id, profile: profile.id } : null;
}

/** Remembers a choice for the URL's domain, most recent last, keeping the newest hosts only. */
export function rememberChoice(memory, url, choice) {
  const host = webHost(url);
  if (!host) return memory ?? {};
  const rest = Object.entries(memory ?? {}).filter(([h]) => h !== host);
  return Object.fromEntries([...rest, [host, { browser: choice.browser, profile: choice.profile }]].slice(-MAX_REMEMBERED_HOSTS));
}
