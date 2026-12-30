// The questions agents ask with `ask` (`capy ui` or MCP). Pure: which one is open, the text the
// user's answer becomes, and when it can be sent.

import { panels } from "@/layout/model.js";
import { t } from "@/lib/i18n.js";

/** Longest written answer, in UTF-8 bytes. It is kept with the panel, so it must stay small. */
export const MAX_ANSWER_BYTES = 20_000;

export const bytesOf = (text) => new TextEncoder().encode(text).length;

const isOpen = (panel) => panel.kind === "question" && !panel.state.answered;

/** The question panel of a local terminal, answered or not → `{ tab, panel }`. */
export function questionOf(ws, terminal) {
  for (const tab of ws.spaces.filter((s) => !s.host).flatMap((s) => s.tabs)) {
    const panel = panels(tab.tree).find((p) => p.kind === "question" && p.state.terminal === terminal);
    if (panel) return { tab, panel };
  }
  return null;
}

/** Whether an agent waits for the answer to a question in this local terminal. */
export function hasOpenQuestion(ws, terminal) {
  const found = ws && questionOf(ws, terminal);
  return Boolean(found && isOpen(found.panel));
}

export const isHalfAnswered = (panel) => isOpen(panel) && (panel.state.option != null || Boolean(panel.state.draft?.trim()));

/** What the agent receives. */
export function answerText({ question, options = [], option = null, draft = "" }) {
  const written = draft.trim();
  return [
    t("Respuesta a tu pregunta «{question}»", { question }),
    option == null ? "" : t("Opción elegida: {option}", { option: options[option] }),
    written,
  ].filter(Boolean).join("\n\n");
}

/** Why the answer cannot be sent now, or null. `agent` is what the daemon sees in the terminal. */
export function whyNotSend({ agent: name, option = null, draft = "" }, agent) {
  if (bytesOf(draft) > MAX_ANSWER_BYTES) return t("La respuesta es demasiado larga: acórtala para enviarla");
  if (!agent) return t("{agent} ya no está en su terminal", { agent: name });
  if (agent.agent !== name) return t("En esa terminal ahora hay otro agente");
  if (agent.state === "working") return t("{agent} todavía no terminó su turno", { agent: name });
  if (agent.state === "waiting") return t("{agent} muestra un aviso en su terminal: respóndelo primero", { agent: name });
  return option == null && !draft.trim() ? t("Elige una opción o escribe una respuesta") : null;
}
