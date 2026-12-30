// The boards of this window, and what the panel says about each. The class that runs them is in
// `live.js`, without capy around it.

import { invoke, listen } from "@/lib/ipc.js";
import { panels } from "@/layout/model.js";
import { t } from "@/lib/i18n.js";
import { LiveBoards } from "@/boards/live.js";

const watchers = new Set();

export const boards = new LiveBoards({ invoke, onChange: () => watchers.forEach((watch) => watch()) });

/** Calls `watch` when the status of any board changes, or one gives the keyboard back. Returns what stops it. */
export function watchBoards(watch) {
  watchers.add(watch);
  return () => watchers.delete(watch);
}

const clicked = new Set();
/** Whether the user clicked inside that board since its panel got the focus, so the keyboard is in it. */
export const isClicked = (panel) => clicked.has(panel);
export const forgetClick = (panel) => clicked.delete(panel);

/** Starts to hear the native side. `onFocus(panel)`: a click inside it. `onZoom(panel, steps)`: Ctrl+wheel over it. `onOpen(panel, message)`: it asks for a file. */
export function hearBoards({ onFocus, onOpen, onZoom }) {
  return listen("board", ({ payload }) => {
    if (payload.kind === "released") {
      clicked.delete(payload.panel);
      return watchers.forEach((watch) => watch());
    }
    if (!boards.receive(payload)) return;
    if (payload.kind === "focused") {
      clicked.add(payload.panel);
      onFocus(payload.panel);
    }
    if (payload.kind === "zoom") onZoom(payload.panel, payload.steps);
    if (payload.kind === "message" && payload.message.type === "open") onOpen(payload.panel, payload.message);
  });
}

/** The board panel of a local terminal → `{ tab, panel }`. */
export function boardOf(ws, terminal) {
  for (const tab of ws.spaces.filter((s) => !s.host).flatMap((s) => s.tabs)) {
    const panel = panels(tab.tree).find((p) => p.kind === "board" && p.state.terminal === terminal);
    if (panel) return { tab, panel };
  }
  return null;
}

/** What covers the gap of a board that is not in use: the text, and the button that loads it. */
export function noticeOf(status, why) {
  if (status === "asks") return { text: t("Este tablero es de antes de abrir capy"), action: t("Cargar") };
  if (status === "full") return { text: t("Ya hay tres tableros a la vista: oculta uno para cargar este"), action: t("Cargar") };
  if (status !== "ended") return null;
  const text = why === "flood" ? t("El tablero envió demasiados datos y se detuvo") : t("El tablero se detuvo");
  return { text: why && why !== "flood" ? `${text}: ${why}` : text, action: t("Cargar de nuevo") };
}
