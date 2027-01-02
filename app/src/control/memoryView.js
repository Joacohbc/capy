// What the Memory panel shows of each thing, and how the text of a topic names its attachments.

import { plainText } from "@/control/spaceEvents.js";
import { t } from "@/lib/i18n.js";

/** `about`: the question that each kind answers, under its title. */
export const KINDS = [
  { kind: "plan", one: () => t("Plan"), list: "plans", title: () => t("Planes"), about: () => t("Hacia dónde va el trabajo y qué sigue") },
  { kind: "topic", one: () => t("Tema"), list: "topics", title: () => t("Temas"), about: () => t("Lo que conviene saber del proyecto") },
  { kind: "decision", one: () => t("Decisión"), list: "decisions", more: "moreDecisions", title: () => t("Decisiones"), about: () => t("Qué se decidió y por qué") },
  { kind: "task", one: () => t("Tarea"), list: "tasks", title: () => t("Tareas"), about: () => t("Quién hace qué") },
  { kind: "conversation", one: () => t("Resultado"), list: "conversations", more: "moreConversations", title: () => t("Resultados"), about: () => t("Qué terminó cada agente") },
];

export const PLAN_STATES = { active: () => t("En curso"), paused: () => t("En pausa"), done: () => t("Terminado") };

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
  const [, folder, name] = /\/(memory|plans|decisions|tasks|sessions)\/([^/]+)\.[a-z]+$/.exec(path) ?? [];
  const kind = { memory: "topic", plans: "plan", decisions: "decision", tasks: "task", sessions: "conversation" }[folder];
  return kind ? { kind, name } : null;
}

/** What an agent calls it: `D12` is the file `0012`. */
export const idOf = (kind, name) => (kind === "decision" ? `D${name.replace(/^0+/, "")}` : name);

/** What to call it in the list and over its content. */
export function labelOf(kind, one) {
  if (kind === "topic" || kind === "plan") return one.name;
  if (kind !== "conversation") return one.about || one.name;
  return (!one.broken && plainText(one.about ?? "")) || one.by || t("Un agente");
}

/** The results of a conversation that say something, the newest first. */
export const resultsOf = (data) => (data.results ?? []).filter((one) => one.summary?.trim()).reverse();

/** The one that is open, or else the first one that there is. */
export function chosen(contents, selected) {
  const has = ({ kind, name, archived }) => (archived ? contents.archived?.some((one) => one.kind === kind && one.name === name) : contents[KINDS.find((one) => one.kind === kind)?.list]?.some((one) => one.name === name));
  if (selected && has(selected)) return selected;
  for (const { kind, list } of KINDS) if (contents[list]?.length) return { kind, name: contents[list][0].name };
  return null;
}
