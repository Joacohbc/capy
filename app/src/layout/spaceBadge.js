// Look of a space's badge: its chosen Material icon, or the first letter on a color derived from the name.
export const initial = (name) => (String(name).match(/[\p{L}\p{N}]/u)?.[0] ?? "?").toUpperCase();
export const hue = (name) => [...String(name)].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7);
const ICON_NAME = /^[a-z0-9][a-z0-9_.-]{0,80}$/;
export const spaceIconUrl = (space) => (space?.icon && ICON_NAME.test(space.icon) ? `/icons/${space.icon}.svg` : null);

/** Material icon names from the icon manifest, without "-open"/light variants. */
export function iconNames(manifest) {
  if (!manifest) return [];
  const names = new Set();
  const add = (v) => { if (typeof v === "string" && !v.endsWith("-open") && !v.endsWith("_light")) names.add(v); };
  for (const key of ["file", "folder", "rootFolder"]) add(manifest[key]);
  for (const key of ["fileNames", "fileExtensions", "folderNames"]) for (const v of Object.values(manifest[key] ?? {})) add(v);
  return [...names].sort();
}
