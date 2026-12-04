// Pure helpers for progressive batch diff loading and explorer-style file trees.

export const DIFF_BATCH_SIZE = 6;

export function compareFileKey(file) {
  return `${file.status}:${file.orig ?? ""}:${file.path}`;
}

/** Returns `{ start, end }` for the next batch of files to load, or `null` when all are loaded. */
export function nextBatchRange(total, loadedCount, batchSize = DIFF_BATCH_SIZE) {
  if (total <= 0 || loadedCount >= total) return null;
  const start = Math.max(0, loadedCount);
  const end = Math.min(total, start + Math.max(1, batchSize));
  return { start, end };
}

function sortNodes(nodes) {
  nodes.sort((a, b) => {
    if (a.kind !== b.kind) return a.kind === "dir" ? -1 : 1;
    return a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: "base" });
  });
  for (const n of nodes) {
    if (n.kind === "dir") sortNodes(n.children);
  }
  return nodes;
}

function compactDirs(nodes) {
  return nodes.map((node) => {
    if (node.kind !== "dir") return node;
    let cur = { ...node, children: compactDirs(node.children) };
    while (cur.children.length === 1 && cur.children[0].kind === "dir") {
      const child = cur.children[0];
      cur = {
        kind: "dir",
        key: child.key,
        name: `${cur.name}/${child.name}`,
        count: child.count,
        children: child.children,
      };
    }
    return cur;
  });
}

function countFiles(node) {
  if (node.kind === "file") return 1;
  let sum = 0;
  for (const c of node.children) sum += countFiles(c);
  node.count = sum;
  return sum;
}

/**
 * Turns a flat `CompareFile[]` list into a sorted, compact-folder tree (matching capy's explorer),
 * preserving each file's original `index` so clicking a leaf jumps straight to its diff card.
 */
export function buildCompareTree(files, filter = "") {
  const needle = filter.trim().toLowerCase();
  const root = { kind: "dir", key: "", name: "", count: 0, children: [] };
  const dirMap = new Map([["", root]]);

  files.forEach((file, index) => {
    if (needle && !file.path.toLowerCase().includes(needle)) return;
    const parts = file.path.split("/").filter(Boolean);
    let parentKey = "";
    for (let i = 0; i < parts.length - 1; i++) {
      const seg = parts[i];
      const key = parentKey ? `${parentKey}/${seg}` : seg;
      let dir = dirMap.get(key);
      if (!dir) {
        dir = { kind: "dir", key, name: seg, count: 0, children: [] };
        dirMap.set(key, dir);
        dirMap.get(parentKey).children.push(dir);
      }
      parentKey = key;
    }
    const name = parts[parts.length - 1] ?? file.path;
    dirMap.get(parentKey).children.push({
      kind: "file",
      key: compareFileKey(file),
      name,
      index,
      file,
    });
  });

  sortNodes(root.children);
  for (const n of root.children) countFiles(n);
  return compactDirs(root.children);
}

/** Flattens a tree from `buildCompareTree` into visible rows, respecting `collapsed` folder keys. */
export function flattenCompareTree(nodes, collapsed = new Set(), depth = 0, out = []) {
  for (const n of nodes) {
    if (n.kind === "dir") {
      const isCollapsed = collapsed.has(n.key);
      out.push({ kind: "dir", key: `d:${n.key}`, dirKey: n.key, name: n.name, depth, count: n.count, collapsed: isCollapsed });
      if (!isCollapsed) flattenCompareTree(n.children, collapsed, depth + 1, out);
    } else {
      out.push({ kind: "file", key: `f:${n.key}`, fileKey: n.key, name: n.name, depth, index: n.index, file: n.file });
    }
  }
  return out;
}
