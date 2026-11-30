// Pure Material Icon Theme resolution, mirroring VS Code's lookup order.

/** Returns the icon stem (SVG name without extension) for a file or folder. */
export function resolveIcon(manifest, name, { dir = false, expanded = false, root = false, light = false } = {}) {
  const lower = name.toLowerCase();
  const pick = (key) => (light && manifest.light?.[key]?.[lower]) || manifest[key]?.[lower];
  if (dir) {
    if (root) return expanded ? manifest.rootFolderExpanded : manifest.rootFolder;
    return (expanded ? pick("folderNamesExpanded") : pick("folderNames")) ?? (expanded ? manifest.folderExpanded : manifest.folder);
  }
  const byName = pick("fileNames");
  if (byName) return byName;
  const parts = lower.split(".");
  for (let i = 1; i < parts.length; i++) {
    const ext = parts.slice(i).join(".");
    const hit = (light && manifest.light?.fileExtensions?.[ext]) || manifest.fileExtensions[ext];
    if (hit) return hit;
  }
  return manifest.file;
}
