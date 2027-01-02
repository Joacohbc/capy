// What the Memory panel shows of each thing, and how the text of a topic names its attachments.

import { t } from "@/lib/i18n.js";

export const KINDS = [
  { kind: "topic", list: "topics", title: () => t("Temas"), none: () => t("Los agentes todavía no guardaron ningún tema.") },
  { kind: "decision", list: "decisions", more: "moreDecisions", title: () => t("Decisiones") },
  { kind: "task", list: "tasks", title: () => t("Tareas") },
  { kind: "conversation", list: "conversations", more: "moreConversations", title: () => t("Conversaciones") },
];

export const STATES = { open: () => t("Pendiente"), doing: () => t("En curso"), done: () => t("Hecha") };

const MIME = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", webp: "image/webp", gif: "image/gif", bmp: "image/bmp", svg: "image/svg+xml" };
export const pictureType = (name) => MIME[name.split(".").pop().toLowerCase()] ?? null;

/** A note writes the names of its attachments as they are, and an address of Markdown has no spaces. */
export const withAddresses = (text) => text.replace(/\]\(assets\/([^()\n]+?)( "[^"\n]*")?\)/g, (_, name, title = "") => `](assets/${encodeURIComponent(decoded(name))}${title})`);

/** The attachment behind an address, or null. */
export const assetOf = (address) => (address.startsWith("assets/") ? decoded(address.slice("assets/".length)) : null);

function decoded(text) {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
}

/** `{ kind, name }` of a file of the memory, from its path; null for the pages that capy writes. */
export function entryOf(path) {
  const [, folder, name] = /\/(memory|decisions|tasks|sessions)\/([^/]+)\.[a-z]+$/.exec(path) ?? [];
  const kind = { memory: "topic", decisions: "decision", tasks: "task", sessions: "conversation" }[folder];
  return kind ? { kind, name } : null;
}

/** What to call it in the list and over its content. */
export const labelOf = (kind, one) => (kind === "topic" ? one.name : kind === "conversation" ? (one.by ?? t("Un agente")) : one.about || one.name);

/** The one that is open, or else the first one that there is. */
export function chosen(contents, selected) {
  const has = ({ kind, name }) => contents[KINDS.find((one) => one.kind === kind)?.list]?.some((one) => one.name === name);
  if (selected && has(selected)) return selected;
  for (const { kind, list } of KINDS) if (contents[list]?.length) return { kind, name: contents[list][0].name };
  return null;
}
