// Loads the icon manifest once and hands out SVG URLs; SVGs load lazily via <img>.
import { resolveIcon } from "@/icons/resolve.js";

let manifest = null;
let loading = null;
let light = false;

export function loadIcons() {
  loading ??= fetch("/icons/manifest.json").then((r) => r.json()).then((m) => (manifest = m));
  return loading;
}

export function setLightIcons(value) {
  light = value;
}

export function iconUrl(name, options = {}) {
  if (!manifest) return null;
  return `/icons/${resolveIcon(manifest, name, { ...options, light })}.svg`;
}
