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

/**
 * Turns what the user typed in a folder picker into an absolute folder: `~` is `home`, a
 * relative path is taken from `base`, and trailing slashes, `.` and `..` are resolved.
 */
export function resolveDir(input, { home = "/", base = "/" } = {}) {
  let raw = String(input ?? "").trim();
  if (!raw) return base;
  if (raw === "~" || raw.startsWith("~/")) raw = home + raw.slice(1);
  else if (!raw.startsWith("/")) raw = `${base}/${raw}`;
  const parts = [];
  for (const part of raw.split("/")) {
    if (!part || part === ".") continue;
    if (part === "..") parts.pop();
    else parts.push(part);
  }
  return "/" + parts.join("/");
}

/** Space name for a folder: its last segment, plus the host for SSH spaces. */
export function spaceNameFor(dir, host = null) {
  const folder = dir === "/" ? "/" : dir.split("/").filter(Boolean).pop() || "/";
  return host ? `${folder} (${host})` : folder;
}

/** Folder path with `home` shown as `~`. */
export function tildify(dir, home) {
  if (!home || home === "/") return dir;
  if (dir === home) return "~";
  return dir.startsWith(home + "/") ? "~" + dir.slice(home.length) : dir;
}
