// The boards a local Space keeps (D80): added newest first, limited, and usable without the window.
import { panels, replacePanel } from "@/layout/model.js";

export const MAX_BOARDS = 30;
const BOARD_ID = /^(\d{13})-[0-9a-f]{8}-\d+$/i;

/** Seconds of a board id, or null when it is not a board id. */
export function boardTime(id) {
  const match = typeof id === "string" ? BOARD_ID.exec(id) : null;
  return match ? Math.floor(Number(match[1]) / 1000) : null;
}

const byAge = (a, b) => (a.id === b.id ? 0 : a.id < b.id ? 1 : -1);
const isPath = (value) => typeof value === "string" && value.startsWith("/") && !value.includes("\0");

/** Keeps the boards that are whole, caps them at 30 and fixes a title that is not text. */
export function cleanBoards(raw) {
  if (!Array.isArray(raw)) return [];
  const seen = new Set();
  const out = [];
  for (const b of raw) {
    if (!b || typeof b !== "object") continue;
    if (typeof b.id !== "string" || !BOARD_ID.test(b.id) || seen.has(b.id)) continue;
    if (!Number.isFinite(b.terminal) || !Number.isFinite(b.started)) continue;
    if (b.text != null && !isPath(b.text)) continue;
    if (b.html != null && !isPath(b.html)) continue;
    seen.add(b.id);
    out.push({
      id: b.id,
      title: typeof b.title === "string" ? b.title : "",
      agent: typeof b.agent === "string" ? b.agent : null,
      terminal: b.terminal,
      started: b.started,
      text: b.text ?? null,
      html: b.html ?? null,
    });
    if (out.length >= MAX_BOARDS) break;
  }
  return out;
}

/** A new board first, without touching the Space it came from. */
export function addBoard(space, board) {
  const [entry] = cleanBoards([board]);
  if (!entry) return space;
  const rest = cleanBoards(space.boards).filter((b) => b.id !== entry.id);
  return { ...space, boards: [entry, ...rest].slice(0, MAX_BOARDS) };
}

/** The boards of the Space, including those open in a panel but no longer in its list, newest first. */
export function boardsOf(space) {
  const open = (space?.tabs ?? []).flatMap((tab) => panels(tab.tree)).filter((panel) => panel.kind === "board").map((panel) => panel.state);
  const known = new Set((space?.boards ?? []).map((board) => board.id));
  // All of them: with its panel open, one can be older than the last 30.
  return [...cleanBoards(space?.boards), ...cleanBoards(open.filter((state) => !known.has(state.id)))].sort(byAge);
}

/** Two windows kept boards at once: union by id, newest first, this one's titles first. */
export function mergeBoards(local, remote) {
  return cleanBoards([...cleanBoards(local), ...cleanBoards(remote)].sort(byAge));
}

/** The board before and after this one, of the same terminal. `capyd` can repeat its number: `started` tells. */
export function neighbours(space, board) {
  const list = boardsOf(space).filter((b) => b.terminal === board.terminal && b.started === board.started);
  const at = list.findIndex((b) => b.id === board.id);
  return { previous: (at >= 0 && list[at + 1]) || null, next: list[at - 1] ?? null };
}

/** Shows `board` in the panel of that terminal and start, keeping its id and zoom. */
export function showBoard(ws, spaceId, board) {
  const space = ws.spaces.find((s) => s.id === spaceId);
  for (const tab of space?.tabs ?? []) {
    const panel = panels(tab.tree).find((p) => p.kind === "board" && p.state?.terminal === board.terminal && p.state?.started === board.started);
    if (!panel) continue;
    const { agent: _, ...state } = board;
    const tree = replacePanel(tab.tree, panel.id, { ...panel, state: { ...panel.state, ...state } });
    const next = { ...tab, tree, ...(panels(tab.tree).length === 1 ? { title: board.title } : {}) };
    const nextWs = { ...ws, spaces: ws.spaces.map((s) => (s.id === spaceId ? { ...s, tabs: s.tabs.map((one) => (one === tab ? next : one)) } : s)) };
    return { ws: nextWs, tabId: tab.id, panelId: panel.id };
  }
  return { ws, tabId: null };
}
