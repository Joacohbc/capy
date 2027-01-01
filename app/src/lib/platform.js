/**
 * What the current transport offers. The desktop has everything; `capy-web` says in its hello
 * which features it serves, and the UI hides the rest instead of failing with «no disponible».
 */

// `agentPanels`: answering the questions of agents and showing their boards.
// `desktopApps`: opening files and folders in local apps (VS Code, file manager, browsers).
// `webPanels`: browser panels, in the desktop app and in capy-web.
const DESKTOP = Object.freeze({ ssh: true, notes: true, updates: true, window: true, plugins: true, desktopNotifications: true, desktopApps: true, agentPanels: true, webPanels: true });

let current = DESKTOP;

/** Features from a `capy-web` hello; anything it does not name is off. */
export function featuresFromHello(hello) {
  const offered = hello?.features && typeof hello.features === "object" ? hello.features : {};
  return Object.freeze(Object.fromEntries(Object.keys(DESKTOP).map((name) => [name, offered[name] === true])));
}

export function setFeatures(features) {
  current = features;
}

export function hasFeature(name) {
  return current[name] === true;
}

let plugins = null;

/** Where `capy-web` serves plugin files (`hello.pluginBase`); `null` on the desktop. */
export function setPluginBase(base) {
  plugins = typeof base === "string" && base.startsWith("/capy-plugin/") ? base : null;
}

export function pluginBase() {
  return plugins;
}

let uploads = null;

/** Where `capy-web` takes files for agents (`hello.uploadUrl`); `null` on the desktop. */
export function setUploadUrl(url) {
  uploads = typeof url === "string" && url.startsWith("/capy-upload/") ? url : null;
}

export function uploadUrl() {
  return uploads;
}
