// Data for the palette's files mode: fuzzy index hits or path completion.
import { invoke } from "@tauri-apps/api/core";
import { iconUrl } from "@/icons/icons.js";
import { t } from "@/lib/i18n.js";

export function expandHome(path, home) {
  return path === "~" ? home : path.startsWith("~/") ? home + path.slice(1) : path;
}

/** Splits "/a/b/par" into the folder to list and the name prefix typed so far. */
export function splitPath(path) {
  const i = path.lastIndexOf("/");
  return { dir: i <= 0 ? "/" : path.slice(0, i), prefix: path.slice(i + 1) };
}

async function pathItems(raw, home, host = null) {
  const full = expandHome(raw.trim(), home);
  const { dir, prefix } = splitPath(full);
  const listing = await invoke("fs_list", { path: dir, host }).catch(() => null);
  const lower = prefix.toLowerCase();
  const matches = (listing?.entries ?? []).filter((e) => e.name.toLowerCase().startsWith(lower)).slice(0, 100);
  const exact = matches.find((e) => e.name === prefix);
  const items = matches.map((e) => ({
    key: e.path, label: e.is_dir ? `${e.name}/` : e.name, positions: [...Array(prefix.length).keys()], detail: dir,
    iconUrl: iconUrl(e.name, { dir: e.is_dir }), kind: e.is_dir ? "dir" : "file", path: e.path,
  }));
  if (prefix && !exact && listing) items.unshift({ key: `create:${full}`, label: t("Crear {name}", { name: prefix }), positions: [], detail: dir, icon: "+", kind: "create", path: full });
  return items;
}

async function indexItems(root, query, host = null) {
  const results = await invoke("index_search", { root, query, host }).catch(() => ({ hits: [] }));
  return results.hits.map((hit) => {
    const name = hit.relative.split("/").pop();
    const offset = hit.relative.length - name.length;
    const dir = hit.relative.slice(0, Math.max(0, offset - 1));
    return {
      key: hit.path, label: name, positions: hit.positions.map((p) => p - offset).filter((p) => p >= 0),
      detail: dir, iconUrl: iconUrl(name), kind: "file", path: hit.path,
    };
  });
}

export function fileSource(root, home, host = null) {
  return (query) => (query.startsWith("/") || query.startsWith("~") ? pathItems(query, home, host) : indexItems(root, query, host));
}
