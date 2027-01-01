// Turns what the user typed or pasted into an http(s) URL: local hosts and host:port get http,
// everything else https.
const LOCAL_ADDRESS = /^(localhost|127\.\d+\.\d+\.\d+|0\.0\.0\.0|\[::1\])(:\d+)?([/?#]|$)/i;
const HOST_PORT = /^[a-z0-9.-]+:\d+([/?#]|$)/i;
/** `mailto:`, `javascript:`…: a name and a colon that neither `//` nor a port follows. */
const OTHER_SCHEME = /^[a-z][a-z0-9+.-]*:(?!\/\/|\d+([/?#]|$))/i;
const LOCAL_HOST = /^(localhost|127\.\d+\.\d+\.\d+|\[::1\])$/;

/** Whether the host name of a parsed URL is this machine. */
export const isLocalHost = (hostname) => LOCAL_HOST.test(hostname);

/** Clipboard text that is worth offering as the link to open. */
export const CLIPBOARD_URL = /^(https?:\/\/\S+|(?:localhost|127\.\d+\.\d+\.\d+)(?::\d+)?(?:[/?#]\S*)?)$/i;

export function normalizeWebUrl(raw) {
  const text = String(raw ?? "").trim();
  if (!text || /\s/.test(text) || OTHER_SCHEME.test(text)) return null;
  const scheme = LOCAL_ADDRESS.test(text) || HOST_PORT.test(text) ? "http://" : "https://";
  const candidate = /^[a-z][a-z0-9+.-]*:\/\//i.test(text) ? text : scheme + text;
  try {
    const parsed = new URL(candidate);
    if ((parsed.protocol !== "http:" && parsed.protocol !== "https:") || !parsed.hostname) return null;
    return parsed.toString();
  } catch {
    return null;
  }
}

const URL_PATTERN = /\bhttps?:\/\/[^\s<>"'`]+/g;
const MAX_URL_IN_TEXT = 2048;
const PUNCTUATION = ".,;:!?'\"";
const CLOSERS = { ")": "(", "]": "[", "}": "{" };

const count = (text, ch) => text.split(ch).length - 1;

/** Drops sentence punctuation and closing brackets that the URL itself never opened. */
function trimUrl(url) {
  const unopened = {};
  for (const [closer, opener] of Object.entries(CLOSERS)) unopened[closer] = count(url, closer) - count(url, opener);
  let end = url.length;
  for (; end > 0; end--) {
    const last = url[end - 1];
    if (PUNCTUATION.includes(last)) continue;
    if (!(unopened[last] > 0)) break;
    unopened[last]--;
  }
  return url.slice(0, end);
}

/** The `http(s)` URLs written in a text, as half-open ranges `[from, to)`. A huge one is left out: cut, it would be another address. */
export function urlsInText(text) {
  const found = [];
  for (const match of text.matchAll(URL_PATTERN)) {
    if (match[0].length > MAX_URL_IN_TEXT) continue;
    const uri = trimUrl(match[0]);
    if (uri.length > "https://".length) found.push({ from: match.index, to: match.index + uri.length, uri });
  }
  return found;
}

/** A link of a document: `https`, except for the servers of this machine, which rarely have it. */
export function secureLink(url) {
  if (!/^http:\/\//i.test(url) || !URL.canParse(url) || isLocalHost(new URL(url).hostname)) return url;
  return url.replace(/^http:/i, "https:");
}

const MAX_REMEMBERED_HOSTS = 200;

/** The domain a choice of browser and profile is remembered for: the host name without `www.`, or null. */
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
 * ones picked, else the first browser's own default profile. Never a clean session:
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
