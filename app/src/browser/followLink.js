// What happens when the user follows a link of a terminal or a document (D61).

import { isAgentProfile, panelBrowser, panelUrl } from "@/browser/webPanels.js";

/**
 * The handler of `onLink`: shows a link in a browser panel and says whether it took it; what it
 * leaves opens outside capy. `window` is what it needs of the app:
 * `hasPanels()`, `intent` (see `newTabIntent`), `browsers()` (`browser_list`), `panels()` of the active
 * Space as `{ panel, … }`, and how to `focus` one of them, `open(url, browsers)` another or `ask(url)` where.
 */
export const linkFollower = (window) => async (link) => {
  if (!window.hasPanels() || !/^https?:\/\//i.test(link)) return false;
  const browsers = await window.browsers().catch(() => []);
  if (!browsers.length) return false;
  // Ctrl is how a link is followed, not a request for a new tab. Here and not before: the click
  // that ends a Ctrl+press arrives while the browsers are looked for.
  window.intent.drop();
  const url = panelUrl(link);
  if (!url) return window.ask(link), true;
  const shown = window.panels().find(({ panel }) => panel.kind === "browser" && panel.state.url === url && !isAgentProfile(panel.state.profile));
  if (shown) window.focus(shown);
  else window.open(url, browsers);
  return true;
};

/**
 * Opens an address in a browser panel, with the browser it asks for or the last one used. With no
 * Chromium to draw it, a link goes outside capy and the rest to the dialog, which says why.
 * `window`: `browsers()`, `last()`, and how to `open(panel)`, `openOutside(url)` or `ask(url)`.
 */
export const panelOpener = (window) => async (wanted, { found = null, isLink = false } = {}) => {
  const choice = panelBrowser(found ?? (await window.browsers()), wanted, window.last());
  if (choice) window.open({ ...wanted, ...choice });
  else if (isLink) await window.openOutside(wanted.url);
  else window.ask(wanted.url);
};
