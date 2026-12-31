// What the agents of a Space did in its memory or told each other (D71), as the user reads it.

import { t } from "@/lib/i18n.js";

const STATES = () => ({ open: t("libre"), doing: t("en curso"), done: t("terminada") });

/** Who did it, and to whom if it is a message. */
export function eventAuthor({ by, to = [] }) {
  // What the core calls a terminal without an agent.
  const from = by === "someone" ? t("Una terminal") : (by ?? t("Tú"));
  if (!to.length) return from;
  const names = [...new Set(to.map((one) => one.agent))];
  return `${from} → ${names.join(", ")}`;
}

export function eventText({ kind, what, state }) {
  if (kind === "topic") return t("guardó «{topic}»", { topic: what });
  if (kind === "decision") return t("decidió: {title}", { title: what });
  if (kind === "task") return t("tarea {task} · {state}", { task: what, state: STATES()[state] ?? state });
  if (kind === "result") return t("terminó un turno");
  if (kind === "outside") return t("cambios hechos a mano");
  return what;
}

/** How many events are newer than the one the user last saw. With none seen, all. */
export function unseenCount(events, seenId) {
  const at = events.findIndex((event) => event.id === seenId);
  return at < 0 ? events.length : at;
}
