/** Opens a link outside capy: the desktop's browser through Rust, a new tab in `capy-web`. */

import { invoke, isWebMode } from "@/lib/ipc.js";
import { t } from "@/lib/i18n.js";

export function openUrl(url) {
  if (!isWebMode()) return invoke("open_url", { url });
  if (!/^https:\/\/|^http:\/\/(localhost|127\.0\.0\.1|\[::1\]):/.test(url)) return Promise.reject(new Error(t("Solo se abren enlaces https o http locales")));
  globalThis.open?.(url, "_blank", "noopener,noreferrer");
  return Promise.resolve();
}
