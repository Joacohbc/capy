/**
 * URL of a plugin file (or of an app icon, plugin `_appicon`): the `capy-plugin://` scheme on the
 * desktop, and in a browser the `/capy-plugin/<key>` route `capy-web` names in its hello. Both
 * serve only what stays inside the plugin's folder.
 */

import { pluginBase } from "@/lib/platform.js";

export function pluginUrl(id, path, base = pluginBase()) {
  const rel = String(path).replace(/^\/+/, "");
  return base ? `${base}/${id}/${rel}` : `capy-plugin://${id}/${rel}`;
}

/** Icon of a running program (`capy.appIcon`), looked up by its executable and window label. */
export function appIconUrl(program, label, base) {
  return `${pluginUrl("_appicon", encodeURIComponent(program), base)}?name=${encodeURIComponent(label)}`;
}
