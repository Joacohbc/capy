// Pure data for the palette modes. Each item: { id, label, detail?, hint?, icon?, run }.

import { t } from "@/lib/i18n.js";
import { panelUrl } from "@/browser/webPanels.js";
import { barTabs } from "@/layout/workspace.js";
import { CLIPBOARD_URL, normalizeWebUrl } from "@/lib/webUrl.js";

export const MAX_COMMAND_MRU = 50;
export const MAX_ALIASES = 100;
export const MAX_RECENT_RUNS = 10;

export function detectMode(text) {
  if (text.startsWith(">")) return { mode: "run", query: text.slice(1).trimStart() };
  if (text.startsWith("@")) {
    const rest = text.slice(1);
    const prefixed = /^([st])(?:\s+(.*))?$/i.exec(rest);
    if (prefixed) {
      return {
        mode: "switch",
        filter: prefixed[1].toLowerCase() === "s" ? "spaces" : "tabs",
        query: (prefixed[2] ?? "").trimStart(),
      };
    }
    return { mode: "switch", filter: null, query: rest.trimStart() };
  }
  if (text.startsWith("/") || text.startsWith("~")) return { mode: "files", query: text };
  return { mode: "commands", query: text };
}

/** A link typed or pasted in commands mode, to open; null for anything else. */
export function linkIn(query) {
  const text = query.trim();
  return text.length <= 2048 && CLIPBOARD_URL.test(text) ? normalizeWebUrl(text) : null;
}

/** Where a link can open, first what Enter does. `hasPanels`: this window shows browser panels. */
export function linkEntries(link, hasPanels) {
  const outside = { key: "link:browser", where: "browser", label: hasPanels ? t("Abrir en tu navegador…") : t("Abrir en navegador"), detail: link, icon: "external" };
  return hasPanels && panelUrl(link) ? [{ key: "link:panel", where: "panel", label: t("Abrir en un panel"), detail: link, icon: "globe" }, outside] : [outside];
}

export function touch(list, value, max) {
  return [value, ...list.filter((v) => v !== value)].slice(0, max);
}

/** Commands sorted by recent use, then alphabetically. */
export function orderCommands(commands, mru) {
  const rankOf = new Map(mru.map((id, i) => [id, i]));
  return [...commands].sort((a, b) => {
    const ra = rankOf.get(a.id) ?? Infinity;
    const rb = rankOf.get(b.id) ?? Infinity;
    return ra - rb || a.title.localeCompare(b.title);
  });
}

/** Parses aliases.json (`{ aliases: [...] }` or a plain array) into validated entries. */
export function parseAliases(json) {
  const list = Array.isArray(json) ? json : Array.isArray(json?.aliases) ? json.aliases : [];
  return list
    .filter((a) => a && typeof a.command === "string" && a.command.trim())
    .slice(0, MAX_ALIASES)
    .map((a) => ({
      name: String(a.name ?? a.command),
      command: a.command,
      description: a.description ? String(a.description) : "",
      place: ["tab", "right", "down", "split"].includes(a.place) ? a.place : "split",
      keepOpen: a.keepOpen !== false,
    }));
}

/** Entries for the `>` mode: aliases first, then recent ad-hoc commands, then the typed text itself. */
export function runEntries(aliases, recent, query) {
  const entries = [
    ...aliases.map((a) => ({ kind: "alias", key: `${a.name} ${a.command}`, ...a })),
    ...recent
      .filter((cmd) => !aliases.some((a) => a.command === cmd))
      .map((cmd) => ({ kind: "recent", key: cmd, name: cmd, command: cmd, description: "reciente", place: "split", keepOpen: true })),
  ];
  return { entries, typed: query.trim() ? { kind: "typed", key: query, name: query.trim(), command: query.trim(), description: t("ejecutar"), place: "split", keepOpen: true } : null };
}

/** Entries for the `@` mode, most recently used tab first. */
export function switchEntries(ws, titleOf, filter = "all") {
  const out = [];
  for (const space of ws.spaces) {
    const tabs = barTabs(space);
    if (filter !== "tabs") out.push({ kind: "space", id: space.id, label: space.name, detail: t("{n} pestañas · {cwd}", { n: tabs.length, cwd: space.cwd ?? "" }), spaceId: space.id, active: space.id === ws.activeSpace });
    if (filter === "spaces") continue;
    const order = [...space.mru, ...tabs.map((tab) => tab.id)].filter((id, i, all) => all.indexOf(id) === i);
    for (const tabId of order) {
      const tab = tabs.find((t) => t.id === tabId);
      if (!tab) continue;
      out.push({ kind: "tab", id: tab.id, label: titleOf(tab), detail: space.name, spaceId: space.id, active: space.id === ws.activeSpace && tab.id === space.activeTab });
    }
  }
  return out;
}
