// Pure helpers for the lazily loaded explorer tree.

export const MAX_EXPANDED = 256;

/** Deepest folders a compacted row can chain through, so a pathological tree never loops long. */
export const MAX_COMPACT = 32;

/** The only visible entry of a loaded listing when it is a folder, else null. */
export function singleChildDir(listing, visible = () => true) {
  let only = null;
  for (const entry of listing?.entries ?? []) {
    if (!visible(entry)) continue;
    if (only || !entry.is_dir) return null;
    only = entry;
  }
  return only;
}

/**
 * Flattens loaded listings into visible rows, depth-first, honoring the expanded set. With
 * `compact`, an expanded folder whose only visible entry is a folder joins it in one row
 * (`java/com/acme`, like VS Code's compact folders): the row's `path` is the deepest folder,
 * `chain` lists every folder in it and `parent` is the folder that lists the row.
 */
export function flatten(root, expanded, listings, visible = () => true, compact = false) {
  const rows = [];
  const walk = (dir, depth) => {
    for (const entry of listings.get(dir)?.entries ?? []) {
      if (!visible(entry)) continue;
      let row = entry;
      const chain = [entry];
      for (let next; compact && row.is_dir && chain.length < MAX_COMPACT && expanded.has(row.path) && (next = singleChildDir(listings.get(row.path), visible));) {
        row = next;
        chain.push(next);
      }
      const open = row.is_dir && expanded.has(row.path);
      rows.push({
        ...row,
        name: chain.map((e) => e.name).join("/"),
        baseName: row.name,
        chain: chain.map((e) => e.path),
        parent: dir,
        depth,
        expanded: open,
        loading: open && !listings.has(row.path),
      });
      if (open) walk(row.path, depth + 1);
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

/**
 * Root of Files: the Space's folder, or, while following the terminal, the focused terminal's current folder
 * (none read yet: the Space's).
 */
export const explorerRoot = ({ follow = "space", terminalDir = null, spaceCwd }) => (follow === "terminal" && terminalDir ? terminalDir : spaceCwd);

/** A folder and the branch of its `repo` (a git status, or null), as a side bar names them: short, and whole in `hint`. */
export function folderPlace(dir, { home = null, repo = null } = {}) {
  const path = tildify(dir, home);
  const withBranch = (folder) => (repo ? `${folder} · ${repo.branch ?? "HEAD"}` : folder);
  return { label: withBranch(path.split("/").findLast(Boolean) ?? "/"), hint: withBranch(path) };
}

/**
 * The folder whose skills are shown. In a repository agents read them from its root, so a folder inside
 * gives that root, or the Space's when the Space is a part of that repository. Elsewhere, from the
 * folder itself: those of a parent, like the home folder, are not of it.
 */
export function skillsRoot({ dir, spaceCwd, repoRoot = null }) {
  const holds = (folder, path) => path === folder || path.startsWith(folder.endsWith("/") ? folder : `${folder}/`);
  if (!repoRoot) return dir;
  return holds(repoRoot, spaceCwd) && holds(spaceCwd, dir) ? spaceCwd : repoRoot;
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

/**
 * Turns `index_search` hits into display rows for the explorer filename filter,
 * applying the explorer's visibility predicate (`showHidden` / `exclude`) to each path segment.
 */
export function formatSearchHits(hits, visible = () => true) {
  const out = [];
  for (const hit of hits ?? []) {
    const rel = hit.relative ?? "";
    const segments = rel.split("/").filter(Boolean);
    if (!segments.length) continue;
    if (!segments.every((name) => visible({ name }))) continue;
    const name = segments[segments.length - 1];
    const dir = segments.slice(0, -1).join("/");
    out.push({ path: hit.path, name, baseName: name, dir, relative: rel, is_dir: false });
  }
  return out;
}
