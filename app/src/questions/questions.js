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

/** Whether `agent` waits for the answer to a question in this local terminal. */
export function hasOpenQuestion(ws, terminal, agent) {
  const found = ws && questionOf(ws, terminal);
  return Boolean(found && isOpen(found.panel) && found.panel.state.agent === agent);
}

/** The user chose or wrote something. `isWriting`: the editor has not given its text yet. */
export const isHalfAnswered = ({ state, ...panel }) => isOpen({ state, ...panel }) && (state.option != null || Boolean(state.isWriting || state.isTooLong || state.draft?.trim()));

/** The change of a panel's state for a new text. One that is too long is not kept with the layout. */
export const draftPatch = (draft) => (bytesOf(draft) > MAX_ANSWER_BYTES ? { isWriting: false, isTooLong: true } : { draft, isWriting: false, isTooLong: false });

/** The same question in the layout of this window (`mine`) and in one saved by another client. */
export function mergeAnswer(mine, theirs) {
  if (mine.id !== theirs.id) return theirs;
  const answered = mine.answered ?? theirs.answered;
  return { ...theirs, ...mine, ...(answered ? { answered } : {}) };
}

/**
 * The questions each terminal asked while this window saw its agent, after an event of a terminal.
 * Enter may only follow an answer while the agent that asked never left its sight.
 */
export function stillAsked(asked, terminal, known, next) {
  return known && next !== known && asked[terminal] ? { ...asked, [terminal]: null } : asked;
}

/** What the agent receives. */
export function answerText({ question, options = [], option = null, draft = "" }) {
  const written = draft.trim();
  return [
    t("Respuesta a tu pregunta «{question}»", { question }),
    option == null ? "" : t("Opción elegida: {option}", { option: options[option] }),
    written,
  ].filter(Boolean).join("\n\n");
}

/** Why the answer cannot be sent now, or null. A text the editor has not given yet (`isWriting`) counts. `agent` is what the daemon sees in the terminal. */
export function whyNotSend({ agent: name, options = [], option = null, draft = "", isWriting = false, isTooLong = false }, agent) {
  if (isTooLong || bytesOf(draft) > MAX_ANSWER_BYTES) return t("La respuesta es demasiado larga: acórtala para enviarla");
  if (!agent) return t("{agent} ya no está en su terminal", { agent: name });
  if (agent.agent !== name) return t("En esa terminal ahora hay otro agente");
  if (agent.state === "working") return t("{agent} todavía no terminó su turno", { agent: name });
  if (agent.state === "waiting") return t("{agent} muestra un aviso en su terminal: respóndelo primero", { agent: name });
  if (option != null || isWriting || draft.trim()) return null;
  return options.length ? t("Elige una opción o escribe una respuesta") : t("Escribe una respuesta");
}
