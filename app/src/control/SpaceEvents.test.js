// @vitest-environment happy-dom
import { flushSync, mount, unmount } from "svelte";
import { fromStore, writable } from "svelte/store";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setLang } from "@/lib/i18n.js";
import SpaceEvents from "@/control/SpaceEvents.svelte";

let shown = null;

const event = (id, extra = {}) => ({
  id,
  at: 1_700_000_000,
  by: "codex",
  terminal: 1,
  kind: "message",
  what: id,
  state: "done",
  channel: "space",
  to: [],
  ...extra,
});

const twentyGroups = () => {
  const events = [];
  let id = 0;
  for (let group = 0; group < 20; group++) {
    const size = group < 10 ? 3 : 2;
    for (let n = 0; n < size; n++) {
      const current = id++;
      events.push(event(`e${current}`, { terminal: group, what: `w${current}` }));
    }
  }
  return events;
};

function mountWith(props) {
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(SpaceEvents, { target, props });
  flushSync();
  return target;
}

function showWithHandlers(props = {}) {
  const handlers = { onFilter: vi.fn(), onSeen: vi.fn(), onOpen: vi.fn(), onAll: vi.fn() };
  const target = mountWith({
    events: [],
    unseen: 0,
    isFolded: false,
    filter: "all",
    limit: null,
    ...handlers,
    ...props,
  });
  return { target, ...handlers };
}

function showReactive(eventsStore, props = {}) {
  const current = fromStore(eventsStore);
  const handlers = { onFilter: vi.fn(), onSeen: vi.fn(), onOpen: vi.fn(), onAll: vi.fn() };
  const target = document.body.appendChild(document.createElement("div"));
  shown = mount(SpaceEvents, {
    target,
    props: {
      get events() { return current.current; },
      unseen: 0,
      isFolded: false,
      filter: "all",
      limit: null,
      ...handlers,
      ...props,
    },
  });
  flushSync();
  return { target, ...handlers };
}

const rows = (target) => [...target.querySelectorAll("[data-group]")];
const eventRows = (target) => [...target.querySelectorAll("[data-event]")];
const buttonWithText = (target, label) => [...target.querySelectorAll("button")].find((b) => b.textContent.trim() === label) ?? null;
const rowWithText = (target, selector, text) => [...target.querySelectorAll(selector)].find((r) => r.textContent.includes(text)) ?? null;

beforeEach(() => setLang("es"));

afterEach(() => {
  if (shown) unmount(shown);
  shown = null;
  document.body.replaceChildren();
  setLang("es");
});

it("shows at most the limit and offers a button for the whole list", () => {
  const { target, onAll } = showWithHandlers({ events: twentyGroups(), limit: 5 });
  expect(rows(target)).toHaveLength(5);
  const all = buttonWithText(target, "Ver todo (50)");
  expect(all).not.toBeNull();
  all.click();
  expect(onAll).toHaveBeenCalledTimes(1);
});

it("shows every group with no limit and no Ver todo button", () => {
  const { target } = showWithHandlers({ events: twentyGroups(), limit: null });
  expect(rows(target)).toHaveLength(20);
  expect(buttonWithText(target, "Ver todo (50)")).toBeNull();
  expect([...target.querySelectorAll("button")].some((b) => b.textContent.includes("Ver todo"))).toBe(false);
});

it("opens a group of one and marks it seen", () => {
  const one = event("one", { what: "hola" });
  const { target, onSeen, onOpen } = showWithHandlers({ events: [one] });
  expect(rows(target)).toHaveLength(1);
  rows(target)[0].click();
  expect(onSeen).toHaveBeenCalled();
  expect(onOpen).toHaveBeenCalledWith(one);
});

it("unfolds a group of several in place and folds it again", () => {
  const events = [event("c", { what: "tres" }), event("b", { what: "dos" }), event("a", { what: "uno" })];
  const { target, onOpen } = showWithHandlers({ events });
  expect(rows(target)).toHaveLength(1);
  expect(eventRows(target)).toHaveLength(0);
  rows(target)[0].click();
  flushSync();
  expect(rows(target)[0].getAttribute("aria-expanded")).toBe("true");
  expect(eventRows(target)).toHaveLength(3);
  expect(onOpen).not.toHaveBeenCalled();
  const chosen = rowWithText(target, "[data-event]", "dos");
  expect(chosen).not.toBeNull();
  chosen.click();
  expect(onOpen).toHaveBeenCalledTimes(1);
  expect(onOpen).toHaveBeenCalledWith(events[1]);
  rows(target)[0].click();
  flushSync();
  expect(rows(target)[0].getAttribute("aria-expanded")).toBe("false");
  expect(eventRows(target)).toHaveLength(0);
});

it("keeps an unfolded group open when a new event arrives on top", () => {
  const store = writable([event("b", { what: "dos" }), event("a", { what: "uno" })]);
  const { target } = showReactive(store);
  rows(target)[0].click();
  flushSync();
  expect(eventRows(target)).toHaveLength(2);
  store.set([event("c", { what: "tres" }), event("b", { what: "dos" }), event("a", { what: "uno" })]);
  flushSync();
  expect(rows(target)).toHaveLength(1);
  expect(rows(target)[0].getAttribute("aria-expanded")).toBe("true");
  expect(eventRows(target)).toHaveLength(3);
});

it("offers filter chips with aria-pressed and reports the chosen filter", () => {
  const { target, onFilter } = showWithHandlers({ events: [event("a")], filter: "all" });
  const chips = [["Todo", "all"], ["Mensajes", "messages"], ["Memoria", "memory"], ["Tareas", "tasks"]];
  for (const [label, value] of chips) {
    const button = buttonWithText(target, label);
    expect(button, label).not.toBeNull();
    expect(button.getAttribute("aria-pressed")).toBe(label === "Todo" ? "true" : "false");
    button.click();
    expect(onFilter).toHaveBeenLastCalledWith(value);
  }
});

it("says there is nothing yet when a filter hides every event", () => {
  const { target } = showWithHandlers({ events: [event("t", { kind: "task", what: "T1" })], filter: "messages" });
  expect(rows(target)).toHaveLength(0);
  expect(target.textContent).toContain("Nada por aquí todavía");
});

it("shows one group, no chips and no Ver todo when folded", () => {
  const { target } = showWithHandlers({ events: twentyGroups(), isFolded: true, limit: 5 });
  expect(rows(target)).toHaveLength(1);
  expect(target.querySelectorAll("button[aria-pressed]")).toHaveLength(0);
  expect([...target.querySelectorAll("button")].some((b) => b.textContent.includes("Ver todo"))).toBe(false);
});

it("marks the groups with one of the newest events, even when a filter hides some", () => {
  const events = [
    event("m1", { by: "codex", terminal: 1, what: "uno" }),
    event("t1", { by: "agy", terminal: 2, kind: "topic", what: "dos" }),
    event("m2", { by: "otro", terminal: 3, what: "tres" }),
  ];
  const first = showWithHandlers({ events, unseen: 2, filter: "all" });
  expect(rows(first.target)).toHaveLength(3);
  expect(rowWithText(first.target, "[data-group]", "uno").classList.contains("is-new")).toBe(true);
  expect(rowWithText(first.target, "[data-group]", "dos").classList.contains("is-new")).toBe(true);
  expect(rowWithText(first.target, "[data-group]", "tres").classList.contains("is-new")).toBe(false);
  unmount(shown);
  shown = null;
  document.body.replaceChildren();

  const second = showWithHandlers({ events, unseen: 2, filter: "messages" });
  expect(rows(second.target)).toHaveLength(2);
  expect(rowWithText(second.target, "[data-group]", "uno").classList.contains("is-new")).toBe(true);
  expect(rowWithText(second.target, "[data-group]", "tres").classList.contains("is-new")).toBe(false);
});
