import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLang } from "@/lib/i18n.js";
import { dayTitle, eventAuthor, eventText, unseenCount } from "@/control/spaceEvents.js";
import * as spaceEvents from "@/control/spaceEvents.js";

const { plainText, filterEvents, groupEvents, groupText } = spaceEvents;

beforeEach(() => setLang("es"));
afterEach(() => setLang("es"));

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

describe("what happened in a Space", () => {
  it("names who did it and who it is for", () => {
    expect(eventAuthor({ by: "codex" })).toBe("codex");
    expect(eventAuthor({ by: null })).toBe("Tú");
    expect(eventAuthor({ by: "someone" })).toBe("Una terminal");
    expect(eventAuthor({ by: "codex", channel: "direct", to: ["agy", "agy", "web"] })).toBe("codex → agy, web");
    expect(eventAuthor({ by: "codex", channel: "topic", to: ["api"] })).toBe("codex → #api");
    expect(eventAuthor({ by: "codex", channel: "space" })).toBe("codex → todo el espacio");
    expect(eventAuthor({ by: "codex", channel: "global" })).toBe("codex → todos");
  });

  it("says each kind in words", () => {
    expect(eventText({ kind: "topic", what: "api" })).toBe("guardó «api»");
    expect(eventText({ kind: "task", what: "T1 Probar", state: "doing" })).toBe("tarea T1 Probar · en curso");
    expect(eventText({ kind: "message", what: "hola" })).toBe("hola");
    expect(eventText({ kind: "other", what: "Revert x" })).toBe("Revert x");
  });

  it("counts what is newer than the last one seen", () => {
    const events = [{ id: "c" }, { id: "b" }, { id: "a" }];
    expect([unseenCount(events, "c"), unseenCount(events, "a"), unseenCount(events, null), unseenCount([], null)]).toEqual([0, 2, 3, 0]);
  });

  it("turns Markdown into one plain line without breaking names or multiplication", () => {
    expect(plainText("**Listo**: `a_b_c` y 2 * 3 * 4\n\n- uno\n- [dos](https://x.dev)")).toBe("Listo: a_b_c y 2 * 3 * 4 uno dos");
    expect(plainText("# Título\n> cita _suave_")).toBe("Título cita suave");
    expect(plainText("```js\nlet a\n```")).toBe("let a");
    expect(plainText("Hecho: ## Cambios - **uno** ```js let a``` #12 C# fin")).toBe("Hecho: Cambios - uno let a #12 C# fin");
  });

  it("keeps what only looks like Markdown, and drops the marks of a cut text", () => {
    for (const text of ["__init__ y _foo", "2**8 y 3**2", "2 *3 y 5", "*.js y *.ts", "a__b"]) expect(plainText(text)).toBe(text);
    expect(plainText("```foo``` y `**x**`")).toBe("foo y **x**");
    expect(plainText("[a](https://x.dev/b_(c)) fin")).toBe("a fin");
    expect(plainText("**uno** *dos* __tres cuatro__ **largo y cor…")).toBe("uno dos tres cuatro largo y cor…");
    expect(plainText("`[a](b)` y _foo_bar_")).toBe("[a](b) y foo_bar");
    expect(plainText("**con `codigo` dentro**")).toBe("con codigo dentro");
  });

  it("filters events by class, keeping the order, and shows all for an unknown filter", () => {
    const events = [
      event("m1", { kind: "message" }),
      event("t1", { kind: "topic" }),
      event("k1", { kind: "task" }),
      event("d1", { kind: "decision" }),
      event("r1", { kind: "result" }),
      event("o1", { kind: "outside" }),
      event("x1", { kind: "other" }),
      event("m2", { kind: "message" }),
    ];
    const ids = (filter) => filterEvents(events, filter).map((one) => one.id);
    expect(ids("all")).toEqual(["m1", "t1", "k1", "d1", "r1", "o1", "x1", "m2"]);
    expect(ids("messages")).toEqual(["m1", "m2"]);
    expect(ids("memory")).toEqual(["t1", "d1", "r1", "o1", "x1"]);
    expect(ids("tasks")).toEqual(["k1"]);
    expect(ids("unknown")).toEqual(["m1", "t1", "k1", "d1", "r1", "o1", "x1", "m2"]);
  });

  it("groups consecutive messages of one agent, terminal and target", () => {
    const events = [
      event("a1", { channel: "topic", to: ["api"] }),
      event("a2", { channel: "topic", to: ["api"] }),
      event("a3", { channel: "topic", to: ["api"] }),
      event("w1", { channel: "topic", to: ["web"] }),
    ];
    expect(groupEvents(events).map((group) => group.count)).toEqual([3, 1]);
  });

  it("keeps apart the same agent in two terminals", () => {
    const events = [event("b", { terminal: 2 }), event("a", { terminal: 1 })];
    expect(groupEvents(events)).toHaveLength(2);
  });

  it("separates a message, a topic and a message of the same agent", () => {
    const events = [event("m2"), event("t1", { kind: "topic", what: "api" }), event("m1")];
    expect(groupEvents(events)).toHaveLength(3);
  });

  it("keeps the id of the oldest event when a new one arrives on top", () => {
    let events = [event("old2"), event("old1")];
    expect(groupEvents(events)[0].id).toBe("old1");
    events = [event("newest"), ...events];
    const [group] = groupEvents(events);
    expect(group.id).toBe("old1");
    expect(group.count).toBe(3);
  });

  it("says a single event as eventText without marks", () => {
    const marked = event("m", { what: "**hola**" });
    expect(groupText(groupEvents([marked])[0])).toBe("hola");
    const simple = event("t", { kind: "topic", what: "api" });
    expect(groupText(groupEvents([simple])[0])).toBe(eventText(simple));
  });

  it("summarises repeated topics once in the order they arrived", () => {
    const events = [
      event("1", { kind: "topic", what: "a" }),
      event("2", { kind: "topic", what: "b" }),
      event("3", { kind: "topic", what: "a" }),
    ];
    const [group] = groupEvents(events);
    expect(group.count).toBe(3);
    expect(groupText(group)).toBe("guardó 2 temas: a, b");
  });

  it("summarises several messages with the newest one in plain text", () => {
    const events = [event("1", { what: "**hola**" }), event("2", { what: "dos" }), event("3", { what: "uno" })];
    expect(groupText(groupEvents(events)[0])).toBe("3 mensajes: hola");
  });

  it("summarises tasks once, ordered by the newest event of each", () => {
    const events = [
      event("1", { kind: "task", what: "T2", state: "done" }),
      event("2", { kind: "task", what: "T1", state: "done" }),
      event("3", { kind: "task", what: "T1", state: "doing" }),
    ];
    expect(groupText(groupEvents(events)[0])).toBe("2 tareas: T2, T1");
  });

  it("summarises decisions newest first", () => {
    const events = [
      event("1", { kind: "decision", what: "X" }),
      event("2", { kind: "decision", what: "Y" }),
    ];
    expect(groupText(groupEvents(events)[0])).toBe("2 decisiones: X, Y");
  });

  it("summarises mixed memory changes with the text of each", () => {
    const events = [
      event("1", { kind: "topic", what: "a" }),
      event("2", { kind: "decision", what: "D" }),
    ];
    expect(groupText(groupEvents(events)[0])).toBe("2 cambios: guardó «a», decidió: D");
  });

  it("never loses an event while grouping fifty mixed ones", () => {
    const kinds = ["message", "topic", "task", "decision"];
    const events = Array.from({ length: 50 }, (_, i) =>
      event(`e${i}`, { kind: kinds[i % kinds.length], by: i % 2 ? "agy" : "codex", what: `w${i}` }),
    );
    const groups = groupEvents(events);
    expect(groups.reduce((sum, group) => sum + group.count, 0)).toBe(50);
    expect(groups.flatMap((group) => group.events.map((one) => one.id)).sort()).toEqual(events.map((one) => one.id).sort());
  });

  it("says how a task is now, not each step", () => {
    const events = [event("2", { kind: "task", what: "T1 Probar", state: "done" }), event("1", { kind: "task", what: "T1 Probar", state: "doing" })];
    expect(groupText(groupEvents(events)[0])).toBe("tarea T1 Probar · terminada");
  });

  it("does not group two days, and names them", () => {
    const at = (...date) => new Date(...date).getTime() / 1000;
    const now = at(2026, 2, 30, 12);
    expect(groupEvents([event("b", { at: at(2026, 2, 30, 0, 5) }), event("a", { at: at(2026, 2, 29, 23, 55) })])).toHaveLength(2);
    expect([dayTitle(now, now), dayTitle(at(2026, 2, 29, 0, 5), now), dayTitle(at(2026, 2, 28), now), dayTitle(at(2025, 11, 1), now)]).toEqual(["Hoy", "Ayer", "28 de marzo", "1 de diciembre de 2025"]);
  });
});

describe("the history of a Space", () => {
  let space;
  let read;
  let onChange;
  let history;
  beforeEach(() => {
    vi.useFakeTimers();
    space = { id: "s1", name: "api", cwd: "/api" };
    read = vi.fn(async ({ id }) => ({ signals: [], events: [event(`${id}-1`)] }));
    onChange = vi.fn();
    history = spaceEvents.createHistory({ spaceOf: () => space, read, onChange });
  });
  afterEach(() => vi.useRealTimers());
  const shownId = () => onChange.mock.lastCall?.[0].id;

  it("is not read while nothing shows it", async () => {
    history.load();
    history.loadSoon();
    await vi.runAllTimersAsync();
    expect(read).not.toHaveBeenCalled();
  });

  it("is read when it is shown, and forgotten when the last one closes", async () => {
    const closeFirst = history.watch();
    const closeSecond = history.watch();
    await vi.runAllTimersAsync();
    expect(read).toHaveBeenLastCalledWith({ id: "s1", name: "api", folder: "/api" });
    expect(shownId()).toBe("s1");
    closeFirst();
    expect(shownId()).toBe("s1");
    history.loadSoon();
    closeSecond();
    read.mockClear();
    await vi.runAllTimersAsync();
    expect(shownId()).toBeNull();
    expect(read).not.toHaveBeenCalled();
  });

  it("reads once for several changes in a row", async () => {
    history.watch();
    await vi.runAllTimersAsync();
    read.mockClear();
    history.loadSoon();
    history.loadSoon();
    await vi.runAllTimersAsync();
    expect(read).toHaveBeenCalledOnce();
  });

  it("drops what arrives late, of another Space or after closing", async () => {
    const close = history.watch();
    space = { id: "s2", name: "web", cwd: "/web" };
    history.load();
    await vi.runAllTimersAsync();
    expect(onChange.mock.calls.map(([loaded]) => loaded.id)).toEqual(["s2"]);
    history.load();
    close();
    await vi.runAllTimersAsync();
    expect(shownId()).toBeNull();
  });

  it("is empty in a Space of another machine, and stays as it was after an error", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    history.watch();
    await vi.runAllTimersAsync();
    read.mockRejectedValueOnce("no");
    onChange.mockClear();
    history.load();
    await vi.runAllTimersAsync();
    expect(onChange).not.toHaveBeenCalled();
    space = { ...space, host: "prod" };
    history.load();
    expect(shownId()).toBeNull();
    vi.restoreAllMocks();
  });
});
