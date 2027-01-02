// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("@/icons/icons.js", () => ({ loadIcons: async () => {}, iconUrl: () => "" }));

import { boardTime } from "@/boards/history.js";
import { DEFAULT_AGENTS, agentIconUrl } from "@/agents/agents.js";
import { dateTime, relativeTime } from "@/git/model.js";
import { setLang } from "@/lib/i18n.js";
import BoardsView from "@/boards/BoardsView.svelte";

const NOW = new Date(2026, 0, 15, 12, 0, 0).getTime();
const MIN = 60_000;
const HOUR = 3_600_000;
const DAY = 86_400_000;

const board = (ms, n, more = {}) => ({
  id: `${ms}-00000000-${n}`,
  title: `Tablero ${n}`,
  agent: "claude",
  terminal: 1,
  started: 9,
  ...more,
});

let mounted = null;

const rows = (target) => [...target.querySelectorAll("button[data-board]")];
const rowOf = (target, id) => rows(target).find((row) => row.dataset.board === id) ?? null;
const groupHead = (target, title) => [...target.querySelectorAll("button:not([data-board])")].find((button) => button.textContent.includes(title)) ?? null;
const readable = (row) => row.getAttribute("aria-label") || row.textContent;
const press = (element, key) => element.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));

function show(props = {}) {
  const target = document.body.appendChild(document.createElement("div"));
  const onOpen = props.onOpen ?? vi.fn();
  mounted = mount(BoardsView, { target, props: { boards: null, shown: null, onOpen, ...props } });
  flushSync();
  return { target, onOpen };
}

const at = (board, field) => dateTime(board[field] / 1000, { now: NOW / 1000 });
const created = (board) => dateTime(boardTime(board.id), { now: NOW / 1000 });
const expiresAt = (board) => `Vence: ${dateTime(board.expires / 1000, { now: NOW / 1000 })}`;

beforeEach(() => {
  setLang("es");
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
});

afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  document.body.replaceChildren();
  vi.useRealTimers();
  setLang("es");
});

it("says boards are only in local Spaces when boards is null", () => {
  const { target } = show({ boards: null });
  expect(target.textContent).toContain("Solo en los espacios de esta máquina");
  expect(rows(target)).toHaveLength(0);
  expect(vi.getTimerCount()).toBe(0);
});

it("says no agent showed a board when the list is empty", () => {
  const { target } = show({ boards: [] });
  expect(target.textContent).toContain("Ningún agente mostró un tablero en este espacio");
  expect(rows(target)).toHaveLength(0);
  expect(vi.getTimerCount()).toBe(0);
});

it("shows a board with all its data and no expired group", () => {
  const b = board(NOW - HOUR, 1, {
    title: "Informe",
    description: "Resumen del trabajo hecho",
    agent: "claude",
    updated: NOW - 30 * MIN,
    expires: NOW + 2 * HOUR,
  });
  const { target } = show({ boards: [b] });
  const row = rowOf(target, b.id);
  expect(row).not.toBeNull();
  expect(row.tagName).toBe("BUTTON");
  const text = readable(row);
  const agent = DEFAULT_AGENTS.find((one) => one.name === "claude");
  expect(text).toContain(b.title);
  expect(text).toContain(b.description);
  expect(text).toContain(agent.label);
  expect(text).toContain(created(b));
  expect(text).toContain(at(b, "updated"));
  expect(text).toContain(expiresAt(b));
  expect(row.querySelector("img")?.getAttribute("src")).toBe(agentIconUrl(DEFAULT_AGENTS, "claude"));
  expect(groupHead(target, "Vencidos")).toBeNull();
});

it("shows only the title and created time of an old board without extras", () => {
  const b = board(NOW - 2 * HOUR, 2, { title: "Antiguo", agent: null });
  const { target } = show({ boards: [b] });
  const row = rowOf(target, b.id);
  expect(row).not.toBeNull();
  const text = readable(row);
  expect(text).toContain("Antiguo");
  expect(text).toContain(created(b));
  expect(text).not.toContain("Vence:");
  expect(text).not.toContain("Venció:");
  expect(row.querySelectorAll("img")).toHaveLength(0);
});

it("puts expired boards in a folded group at the end that opens on click and opens its boards", () => {
  const first = board(NOW - HOUR, 1, { expires: NOW + DAY });
  const stale = board(NOW - 2 * HOUR, 2, { expires: NOW - MIN });
  const second = board(NOW - 3 * HOUR, 3, { expires: NOW + DAY });
  const old = board(NOW - 4 * HOUR, 4, { expires: NOW - 2 * MIN });
  const { target, onOpen } = show({ boards: [first, stale, second, old] });
  expect(rows(target).map((row) => row.dataset.board)).toEqual([first.id, second.id]);
  const head = groupHead(target, "Vencidos");
  expect(head).not.toBeNull();
  expect(head.textContent).toContain("Vencidos");
  expect(head.textContent).toContain("2");
  expect(head.getAttribute("aria-expanded")).toBe("false");
  expect(rowOf(target, stale.id)).toBeNull();
  expect(rowOf(target, old.id)).toBeNull();

  head.click();
  flushSync();
  expect(groupHead(target, "Vencidos").getAttribute("aria-expanded")).toBe("true");
  expect(rows(target).map((row) => row.dataset.board)).toEqual([first.id, second.id, stale.id, old.id]);

  rowOf(target, stale.id).click();
  flushSync();
  expect(onOpen).toHaveBeenCalledTimes(1);
  expect(onOpen).toHaveBeenCalledWith(stale);
});

it("keeps the expired group folded at first also when every board is expired", () => {
  const first = board(NOW - HOUR, 1, { expires: NOW - MIN });
  const second = board(NOW - 2 * HOUR, 2, { expires: NOW - 2 * MIN });
  const { target } = show({ boards: [first, second] });
  const head = groupHead(target, "Vencidos");
  expect(head).not.toBeNull();
  expect(head.textContent).toContain("2");
  expect(head.getAttribute("aria-expanded")).toBe("false");
  expect(rows(target)).toHaveLength(0);

  head.click();
  flushSync();
  expect(rows(target).map((row) => row.dataset.board)).toEqual([first.id, second.id]);
});

it("moves a board to Vencidos and refreshes its ago text when its time comes", () => {
  const expiring = board(NOW - 30_000, 1, { expires: NOW + 2 * MIN });
  const lasting = board(NOW - 30_000, 2, { expires: NOW + DAY });
  const { target } = show({ boards: [expiring, lasting] });
  expect(rows(target).map((row) => row.dataset.board)).toEqual([expiring.id, lasting.id]);
  expect(readable(rowOf(target, expiring.id))).toContain(relativeTime(boardTime(expiring.id), NOW / 1000));
  expect(groupHead(target, "Vencidos")).toBeNull();

  const later = NOW + 2 * MIN + 1000;
  vi.advanceTimersByTime(2 * MIN + 1000);
  flushSync();

  expect(groupHead(target, "Vencidos")).not.toBeNull();
  expect(groupHead(target, "Vencidos").getAttribute("aria-expanded")).toBe("false");
  expect(rows(target).map((row) => row.dataset.board)).toEqual([lasting.id]);
  expect(readable(rowOf(target, lasting.id))).not.toContain(relativeTime(boardTime(expiring.id), NOW / 1000));
  expect(readable(rowOf(target, lasting.id))).toContain(relativeTime(boardTime(lasting.id), later / 1000));

  groupHead(target, "Vencidos").click();
  flushSync();
  expect(rowOf(target, expiring.id)).not.toBeNull();
});

it("clears its timer when destroyed", () => {
  const b = board(NOW, 1, { expires: NOW + 2 * MIN });
  show({ boards: [b] });
  expect(vi.getTimerCount()).toBeGreaterThan(0);
  unmount(mounted);
  mounted = null;
  expect(vi.getTimerCount()).toBe(0);
});

it("opens the board on click once", () => {
  const first = board(NOW, 1, { expires: NOW + DAY });
  const second = board(NOW - 1000, 2, { expires: NOW + DAY });
  const { target, onOpen } = show({ boards: [first, second] });
  rowOf(target, first.id).click();
  flushSync();
  expect(onOpen).toHaveBeenCalledTimes(1);
  expect(onOpen).toHaveBeenCalledWith(first);
});

it("opens the board on Enter once", () => {
  const b = board(NOW, 1, { expires: NOW + DAY });
  const { target, onOpen } = show({ boards: [b] });
  press(rowOf(target, b.id), "Enter");
  flushSync();
  expect(onOpen).toHaveBeenCalledTimes(1);
  expect(onOpen).toHaveBeenCalledWith(b);
});

it("moves focus between visible rows with ArrowDown and ArrowUp", () => {
  const first = board(NOW, 1, { expires: NOW + DAY });
  const second = board(NOW - 1000, 2, { expires: NOW + DAY });
  const stale = board(NOW - 2000, 3, { expires: NOW - MIN });
  const { target } = show({ boards: [first, second, stale] });
  groupHead(target, "Vencidos").click();
  flushSync();
  const [r1, r2, r3] = rows(target);
  r1.focus();
  press(r1, "ArrowDown");
  flushSync();
  expect(document.activeElement).toBe(r2);
  press(r2, "ArrowDown");
  flushSync();
  expect(document.activeElement).toBe(r3);
  press(r3, "ArrowUp");
  flushSync();
  expect(document.activeElement).toBe(r2);
  press(r2, "ArrowUp");
  flushSync();
  expect(document.activeElement).toBe(r1);
});

it("gives the keyboard to the first board, or to the group when all expired", () => {
  const { target } = show({ boards: [board(NOW, 1), board(NOW - 1000, 2)] });
  mounted.focus();
  expect(document.activeElement).toBe(rows(target)[0]);
  unmount(mounted);
  const expired = show({ boards: [board(NOW, 1, { expires: NOW - MIN })] });
  mounted.focus();
  expect(document.activeElement).toBe(groupHead(expired.target, "Vencidos"));
});

it("marks the shown boards with aria-current", () => {
  const selected = board(NOW, 1, { expires: NOW + DAY });
  const other = board(NOW - 1000, 2, { expires: NOW + DAY });
  const stale = board(NOW - 2000, 3, { expires: NOW - MIN });
  const { target } = show({ boards: [selected, other, stale], shown: new Set([selected.id, stale.id]) });
  expect(rowOf(target, selected.id).getAttribute("aria-current")).toBe("true");
  expect(rowOf(target, other.id).getAttribute("aria-current")).not.toBe("true");
  groupHead(target, "Vencidos").click();
  flushSync();
  expect(rowOf(target, stale.id).getAttribute("aria-current")).toBe("true");
});

it("asks to delete a board with its button or the key, without opening it", () => {
  const onDelete = vi.fn();
  const one = board(NOW - MIN, 1);
  const { target, onOpen } = show({ boards: [one], onDelete });
  target.querySelector(".delete").click();
  press(rowOf(target, one.id), "Delete");
  expect(onDelete.mock.calls).toEqual([[one], [one]]);
  expect(onOpen).not.toHaveBeenCalled();
  expect(target.querySelector(".delete").getAttribute("aria-label")).toContain("Tablero 1");
});
