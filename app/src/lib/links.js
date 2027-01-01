import { invoke, isWebMode } from "@/lib/ipc.js";
import { t } from "@/lib/i18n.js";
import { isLocalHost } from "@/lib/webUrl.js";

let showInPanel = async () => false;

/** How the window shows a link in a browser panel; `show(url)` resolves to whether it took it. */
export const onLink = (show) => (showInPanel = show);

/** Follows a link of a terminal or a document: in a browser panel, or outside capy where there are none. */
export async function openLink(url) {
  if (!(await showInPanel(url))) await openUrl(url);
}

/**
 * `https`, or `http` on this machine: parsed, because `http://localhost:80@other.host` only looks
 * local. Without `//`, a page would resolve it against its own address: `https:index.html`.
 */
function opensInTab(url) {
  if (!/^https?:\/\//i.test(url) || !URL.canParse(url)) return false;
  const { protocol, hostname, username, password } = new URL(url);
  return protocol === "https:" || (protocol === "http:" && isLocalHost(hostname) && !username && !password);
}

/** Opens a link outside capy: the desktop's browser through Rust, a new tab in `capy-web`. */
export function openUrl(url) {
  if (!isWebMode()) return invoke("open_url", { url });
  if (!opensInTab(url)) return Promise.reject(new Error(t("Solo se abren enlaces https o http locales")));
  globalThis.open?.(url, "_blank", "noopener,noreferrer");
  return Promise.resolve();
}
