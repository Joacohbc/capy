/**
 * Palette commands that need a feature of the desktop transport. In `capy-web` they are not
 * registered at all, so they never show up or fail with «no disponible».
 */

import { hasFeature } from "@/lib/platform.js";

export const COMMAND_FEATURES = Object.freeze({
  "app.checkUpdates": "updates",
  "app.restartUpdate": "updates",
  "git.openInVSCode": "desktopApps",
  "space.openInVSCode": "desktopApps",
  "browser.open": "desktopApps",
  "browser.edit": "desktopApps",
  "web.serve": "desktopApps",
  "web.phone": "desktopApps",
  "config.openFolder": "desktopApps",
  "note.new": "notes",
  "space.connectSsh": "ssh",
  "ssh.reconnect": "ssh",
  "ssh.disconnect": "ssh",
});

export function commandAvailable(id, has = hasFeature) {
  const feature = COMMAND_FEATURES[id];
  return !feature || has(feature);
}
