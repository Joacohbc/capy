// Pure helpers for the lazily loaded explorer tree.

export const MAX_EXPANDED = 256;

/** Flattens loaded listings into visible rows, depth-first, honoring the expanded set. */
export function flatten(root, expanded, listings, visible = () => true) {
  const rows = [];
  const walk = (dir, depth) => {
    for (const entry of listings.get(dir)?.entries ?? []) {
      if (!visible(entry)) continue;
      const open = entry.is_dir && expanded.has(entry.path);
      rows.push({ ...entry, depth, expanded: open, loading: open && !listings.has(entry.path) });
      if (open) walk(entry.path, depth + 1);
    }
  };
  walk(root, 0);
  return rows;
}

export function parentOf(path) {
  const i = path.lastIndexOf("/");
  return i <= 0 ? "/" : path.slice(0, i);
}

export function relativeTo(root, path) {
  if (path === root) return ".";
  return path.startsWith(root + "/") ? path.slice(root.length + 1) : path;
}

/** Collapsing a folder also collapses (and forgets) everything below it. */
export function collapse(expanded, path) {
  return new Set([...expanded].filter((p) => p !== path && !p.startsWith(path + "/")));
}

export function expand(expanded, path) {
  const next = new Set(expanded);
  next.add(path);
  if (next.size > MAX_EXPANDED) next.delete(next.values().next().value);
  return next;
}

/** Drops listings that are neither the root nor expanded, keeping memory bounded. */
export function prune(listings, root, expanded) {
  for (const dir of [...listings.keys()]) if (dir !== root && !expanded.has(dir)) listings.delete(dir);
}
