// Opens pages in the user's own browser, with a profile of theirs remembered for each site.

import { CLEAN } from "@/browser/webPanels.js";
import { habitualChoice, rememberChoice } from "@/lib/webUrl.js";

const BROWSER = "capy.web.browser";
const PROFILE = "capy.web.profile";
const DOMAINS = "capy.web.domains";

function domainsIn(storage) {
  try {
    return JSON.parse(storage.getItem(DOMAINS)) ?? {};
  } catch {
    return {};
  }
}

/**
 * Opens `url` (none: only the browser) as a window of its own (`app`) or with the browser's tabs,
 * with the profile asked for or else the last used. `remember`: the user picked that profile for
 * this site. Without a Chromium it opens with `openUrl`. Resolves to false when nothing could open.
 */
export async function launchBrowser({ invoke, openUrl, storage }, { url, app = false, browser = null, profile = null, remember = false }) {
  const browsers = await invoke("web_browsers");
  const domains = domainsIn(storage);
  const last = { browser: storage.getItem(BROWSER), profile: storage.getItem(PROFILE) };
  const exists = Boolean(browsers.find((b) => b.id === browser)?.profiles.some((p) => p.id === profile));
  const choice = exists ? { browser, profile } : habitualChoice(browsers, domains, last, url);
  if (!choice) {
    if (!url) return false;
    await openUrl(url);
    return true;
  }
  await invoke("web_launch", { ...choice, url, app });
  if (!remember || !exists || profile === CLEAN) return true;
  storage.setItem(BROWSER, browser);
  storage.setItem(PROFILE, profile);
  storage.setItem(DOMAINS, JSON.stringify(rememberChoice(domains, url, choice)));
  return true;
}
