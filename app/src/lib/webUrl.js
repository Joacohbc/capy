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
