// The boards a local Space keeps (D80): added newest first, limited, and usable without the window.
import { panels, replacePanel } from "@/layout/model.js";

export const MAX_BOARDS = 30;
/** More than the boards that another window could still have. */
const MAX_DELETED = 1000;
const MAX_DESCRIPTION = 200;
const BOARD_ID = /^(\d{13})-[0-9a-f]{8}-\d+$/i;

/** Seconds of a board id, or null when it is not a board id. */
export function boardTime(id) {
  const match = typeof id === "string" ? BOARD_ID.exec(id) : null;
  return match ? Math.floor(Number(match[1]) / 1000) : null;
}

const byAge = (a, b) => (a.id === b.id ? 0 : a.id < b.id ? 1 : -1);
const isTime = (value) => Number.isSafeInteger(value) && value > 0;
const changedAt = ({ id, updated }) => updated ?? Number(BOARD_ID.exec(id)?.[1] ?? 0);

/** The time of a new change: after the last one, also when the clock went back. */
export const nextChange = (board, now) => Math.max(now, changedAt(board) + 1);

/** What its live part runs under: another one when an agent changes its HTML, so that it loads again. */
export const boardKey = ({ id, liveAt }) => (liveAt ? `${id}@${liveAt}` : id);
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
      ...(typeof b.description === "string" && b.description ? { description: [...b.description].slice(0, MAX_DESCRIPTION).join("") } : {}),
      ...(isTime(b.updated) ? { updated: b.updated } : {}),
      ...(isTime(b.liveAt) ? { liveAt: b.liveAt } : {}),
      ...(isTime(b.expires) ? { expires: b.expires } : {}),
    });
    if (out.length >= MAX_BOARDS) break;
  }
  return out;
}

/** The ids of the boards that the user deleted, the newest boards first: another window may still have them. */
export const cleanDeleted = (raw) => [...new Set((Array.isArray(raw) ? raw : []).filter((id) => typeof id === "string" && BOARD_ID.test(id)))].sort().reverse().slice(0, MAX_DELETED);

/** Without the ones that were deleted. */
export const withoutDeleted = (boards, deleted) => (deleted?.length ? boards.filter((board) => !deleted.includes(board.id)) : boards);

/** The Space without that board in its list, and it does not come back from another window. */
export const dropBoard = (space, id) => ({
  ...space,
  ...(space.boards ? { boards: space.boards.filter((board) => board.id !== id) } : {}),
  deletedBoards: cleanDeleted([id, ...(space.deletedBoards ?? [])]),
});

/** A new board first, without touching the Space it came from. */
export function addBoard(space, board) {
  const [entry] = cleanBoards([board]);
  if (!entry) return space;
  const rest = cleanBoards(space.boards).filter((b) => b.id !== entry.id);
  return { ...space, boards: [entry, ...rest].slice(0, MAX_BOARDS) };
}

/** `boards` as they were changed last in `known`, which may not tell the agent. */
export const withChanges = (boards, known) =>
  boards.map((board) => {
    const newest = known.reduce((best, one) => (one.id === best.id && changedAt(one) > changedAt(best) ? one : best), board);
    return newest === board ? board : { ...newest, agent: newest.agent ?? board.agent };
  });

/** The boards of the Space, including those open in a panel but no longer in its list, newest first. */
export function boardsOf(space) {
  const open = (space?.tabs ?? []).flatMap((tab) => panels(tab.tree)).filter((panel) => panel.kind === "board").map((panel) => panel.state);
  const known = new Set((space?.boards ?? []).map((board) => board.id));
  // All of them: with its panel open, one can be older than the last 30.
  const all = [...withChanges(cleanBoards(space?.boards), cleanBoards(open)), ...cleanBoards(open.filter((state) => !known.has(state.id)))];
  return withoutDeleted(all, space?.deletedBoards).sort(byAge);
}

/** Two windows kept boards at once: union by id, newest first, each one as it was changed last. */
export function mergeBoards(local, remote) {
  return cleanBoards([...cleanBoards(local), ...cleanBoards(remote)].sort((a, b) => byAge(a, b) || changedAt(b) - changedAt(a)));
}

/** The tab with the panels of `board` as it is now, keeping their zoom. */
function withBoard(tab, board) {
  const { agent: _, ...state } = board;
  const old = panels(tab.tree).filter((p) => p.kind === "board" && p.state?.id === board.id && changedAt(p.state) < changedAt(board));
  if (!old.length) return tab;
  const tree = old.reduce((rest, p) => replacePanel(rest, p.id, { ...p, state: { ...p.state, ...state } }), tab.tree);
  return { ...tab, tree, ...(panels(tree).length === 1 ? { title: board.title } : {}) };
}

/** The panels of a Space show its boards as they were changed last. */
export const refreshBoards = (space, boards = space.boards ?? []) => ({ ...space, tabs: space.tabs.map((tab) => boards.reduce(withBoard, tab)) });

/** Changes a board in every Space of this machine that has it: its terminal may have moved. */
export function updateBoard(ws, board) {
  const change = (space) => refreshBoards({ ...space, ...(space.boards ? { boards: space.boards.map((one) => (one.id === board.id ? board : one)) } : {}) }, [board]);
  return { ...ws, spaces: ws.spaces.map((space) => (space.host ? space : change(space))) };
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
    const { zoom } = panel.state;
    const tree = replacePanel(tab.tree, panel.id, { ...panel, state: { ...state, ...(zoom ? { zoom } : {}) } });
    const next = { ...tab, tree, ...(panels(tab.tree).length === 1 ? { title: board.title } : {}) };
    const nextWs = { ...ws, spaces: ws.spaces.map((s) => (s.id === spaceId ? { ...s, tabs: s.tabs.map((one) => (one === tab ? next : one)) } : s)) };
    return { ws: nextWs, tabId: tab.id, panelId: panel.id };
  }
  return { ws, tabId: null };
}
