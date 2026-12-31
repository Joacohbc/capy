// The questions agents ask with `ask` (`capy ui` or MCP). Pure: which one is open, the text the
// user's answer becomes, and when it can be sent.

import { panels } from "@/layout/model.js";
import { t } from "@/lib/i18n.js";

/** Longest written answer, in UTF-8 bytes. It is kept with the panel, so it must stay small. */
export const MAX_ANSWER_BYTES = 20_000;

export const bytesOf = (text) => new TextEncoder().encode(text).length;

const isOpen = (panel) => panel.kind === "question" && !panel.state.answered;

/**
 * The question panel of a local terminal, answered or not → `{ tab, panel }`. Ids sort by age: opening
 * a closed tab again can bring back an older question, which is no longer the one that counts.
 */
export function questionOf(ws, terminal) {
  let last = null;
  for (const tab of ws.spaces.filter((s) => !s.host).flatMap((s) => s.tabs)) {
    for (const panel of panels(tab.tree)) {
      if (panel.kind === "question" && panel.state.terminal === terminal && !(last?.panel.state.id >= panel.state.id)) last = { tab, panel };
    }
  }
  return last;
}

/**
 * Whether the state of that panel, in any tab, takes `patch` from the question `id`: it still shows
 * it, and what the agent received does not change, although its editor closes later.
 */
export function takesPatch(ws, panelId, id, patch) {
  const panel = ws.spaces.flatMap((s) => s.tabs).flatMap((t) => panels(t.tree)).find((p) => p.id === panelId && p.state.id === id);
  if (!panel) return false;
  return "answered" in patch || !panel.state.answered || panel.state.answered === "taken";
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

/** Each window's own: whether its editor holds a text that the panel does not have. Never saved. */
export function savedAnswer({ isWriting: _w, isTooLong: _l, ...state }) {
  return state;
}

/** From what says the most to the least: every window has to end with the same one. */
const DELIVERIES = ["sent", "typed", "taken"];

/**
 * The question of a panel in this window (`mine`) and in the copy another client saved. `base` is the
 * last copy both had: what this window did not change since then comes from the other one.
 */
export function mergeAnswer(mine, theirs, base) {
  if (mine.id !== theirs.id) {
    // Ids sort by age, and a new question takes the panel of the last one. The window that placed it
    // did not know yet what the user was writing in the other: that text goes on in the new one.
    const [newer, older] = mine.id > theirs.id ? [mine, theirs] : [theirs, mine];
    // What both already knew, the other window had when it asked: there it was answered or left.
    const isNews = base?.id !== older.id || (base.draft ?? "") !== (older.draft ?? "");
    const isUnsent = isNews && !older.answered && older.agent === newer.agent && older.draft?.trim();
    return isUnsent && !newer.answered && !newer.draft?.trim() ? { ...newer, draft: older.draft } : newer;
  }
  const known = base?.id === mine.id ? base : {};
  const merged = { ...theirs, ...mine };
  for (const key of ["option", "draft", "zoom"]) if ((mine[key] ?? null) === (known[key] ?? null)) merged[key] = theirs[key];
  const answered = DELIVERIES.find((delivery) => delivery === mine.answered || delivery === theirs.answered);
  if (!answered) return merged;
  // The panel shows what the agent received: the answer of the window that sent it.
  const sent = [mine, theirs].filter((state) => state.answered === answered);
  const { option = null, draft = "" } = sent.length === 1 && answered !== "taken" ? sent[0] : merged;
  return { ...merged, option, draft, answered };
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

/** Why the answer cannot be sent now, or null. A text the editor has not given yet (`isWriting`) counts. `agent` is what the daemon sees in the terminal, and `isLast` whether it asked nothing after this. */
export function whyNotSend({ agent: name, options = [], option = null, draft = "", isWriting = false, isTooLong = false }, agent, isLast = true) {
  if (!isLast) return t("{agent} hizo otra pregunta después de esta", { agent: name });
  if (isTooLong || bytesOf(draft) > MAX_ANSWER_BYTES) return t("La respuesta es demasiado larga: acórtala para enviarla");
  if (!agent) return t("{agent} ya no está en su terminal", { agent: name });
  if (agent.agent !== name) return t("En esa terminal ahora hay otro agente");
  if (agent.state === "working") return t("{agent} todavía no terminó su turno", { agent: name });
  if (agent.state === "waiting") return t("{agent} muestra un aviso en su terminal: respóndelo primero", { agent: name });
  if (option != null || isWriting || draft.trim()) return null;
  return options.length ? t("Elige una opción o escribe una respuesta") : t("Escribe una respuesta");
}
