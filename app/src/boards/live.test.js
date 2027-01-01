import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LiveBoards, MAX_LIVE, PING_MS, UNLOAD_MS } from "@/boards/live.js";

/** The number of the last load of a panel, which the native side repeats in what it tells. */
const loadOf = (panel) => called("board_open").findLast((args) => args.panel === panel)?.load;
const tell = (panel, event, load = loadOf(panel)) => boards.receive({ panel, load, ...event });
const READ = { document: "x", fonts: [], families: "A,B" };
const RECT = { x: 1, y: 2, width: 3, height: 4 };
let invoke, boards;

const called = (name) => invoke.mock.calls.filter(([command]) => command === name).map(([, args]) => args);
const lastPlace = (panel) => called("board_place").filter((args) => args.panel === panel).at(-1);
async function open(panel, id = `b-${panel}`) {
  boards.allow(id);
  const load = vi.fn(async () => ({ document: `<p>${id}</p>`, fonts: [], families: "A,B" }));
  const loading = boards.show(panel, id, load);
  boards.place(panel, RECT);
  await loading;
  tell(panel, { kind: "ready" });
  return load;
}

beforeEach(() => {
  vi.useFakeTimers();
  invoke = vi.fn(async (command) => (command === "board_ping" ? true : null));
  boards = new LiveBoards({ invoke });
});
afterEach(() => vi.useRealTimers());

describe("the boards that run", () => {
  it("run by themselves only when an agent opened them since capy started", async () => {
    const load = vi.fn(async () => READ);
    expect(boards.statusOf("p", "old")).toBe("asks");
    await boards.show("p", "old", load);
    expect([load.mock.calls.length, called("board_open").length]).toEqual([0, 0]);
    await boards.show("p", "old", load, { click: true });
    expect(called("board_open")).toEqual([{ panel: "p", load: expect.any(Number), document: "x", fonts: [] }]);
  });

  it("are seen only once loaded, in their last place", async () => {
    boards.allow("b");
    const loading = boards.show("p", "b", async () => READ);
    boards.place("p", RECT, 2);
    await loading;
    expect(lastPlace("p").rect).toBeNull();
    tell("p", { kind: "ready" });
    expect(lastPlace("p")).toEqual({ panel: "p", rect: RECT, zoom: 2, turn: expect.any(Number) });
  });

  it("are seen where their panel said before they were known", async () => {
    boards.allow("b");
    boards.place("p", RECT, 1.5);
    await boards.show("p", "b", async () => READ);
    tell("p", { kind: "ready" });
    expect(lastPlace("p")).toEqual({ panel: "p", rect: RECT, zoom: 1.5, turn: expect.any(Number) });
  });

  it("leave the panel when it gets another board, also one without a live part", async () => {
    await open("p", "new");
    const load = loadOf("p");
    boards.leave("p");
    boards.take("p", "old");
    boards.place("p", RECT);
    expect(called("board_close")).toEqual([{ panel: "p", load }]);
    expect(lastPlace("p").rect).toBeNull();
    expect(boards.whyOf("p")).toBe("");
  });

  it("stay when the panel keeps its board", async () => {
    await open("p", "same");
    boards.take("p", "same");
    expect(called("board_close")).toEqual([]);
  });

  it("are not ended by what the board before them still says", async () => {
    await open("p");
    const old = loadOf("p");
    const opening = open("p", "new");
    tell("p", { kind: "ended", flood: false }, old);
    await opening;
    expect(tell("p", { kind: "ended", flood: false }, old)).toBe(false);
    expect([boards.statusOf("p", "new"), called("board_close").length]).toEqual(["live", 1]);
  });

  it("end when the user stopped them before they opened", async () => {
    let opened;
    invoke.mockImplementation((command) => (command === "board_open" ? new Promise((resolve) => (opened = resolve)) : Promise.resolve(null)));
    boards.allow("b");
    const loading = boards.show("p", "b", async () => READ);
    await vi.waitFor(() => expect(opened).toBeDefined());
    boards.stop("p");
    opened();
    await loading;
    expect(called("board_close").at(-1)).toEqual({ panel: "p", load: loadOf("p") });
    expect([boards.statusOf("p", "b"), called("board_close").length]).toEqual(["ended", 2]);
  });

  it("load once however many times the panel is shown", async () => {
    await open("p");
    const again = vi.fn();
    await boards.show("p", "b-p", again);
    expect(again).not.toHaveBeenCalled();
  });

  it("end when another board takes their panel, or the panel closes", async () => {
    await open("p");
    await open("p", "new");
    expect(called("board_close")).toEqual([{ panel: "p", load: called("board_open")[0].load }]);
    boards.keep(new Set(["other"]));
    expect(called("board_close")).toHaveLength(2);
    expect(boards.statusOf("p", "new")).toBe("off");
  });

  it("do not stay when the panel closes during the load", async () => {
    boards.allow("b");
    let give;
    const loading = boards.show("p", "b", () => new Promise((resolve) => (give = resolve)));
    boards.keep(new Set());
    give("x");
    await loading;
    expect(called("board_open")).toEqual([]);
  });

  it("end a while after leaving the screen, not while a layer covers them", async () => {
    await open("p");
    boards.place("p", null);
    vi.advanceTimersByTime(UNLOAD_MS * 2);
    expect(boards.statusOf("p", "b-p")).toBe("live");
    boards.leave("p");
    vi.advanceTimersByTime(UNLOAD_MS - PING_MS);
    expect(boards.statusOf("p", "b-p")).toBe("live");
    vi.advanceTimersByTime(PING_MS * 2);
    expect([boards.statusOf("p", "b-p"), called("board_close").length]).toEqual(["off", 1]);
    expect(vi.getTimerCount(), "nothing is left running").toBe(0);
  });

  it("stay when the panel comes back in time", async () => {
    await open("p");
    boards.leave("p");
    expect(lastPlace("p").rect).toBeNull();
    vi.advanceTimersByTime(UNLOAD_MS - PING_MS);
    await boards.show("p", "b-p", vi.fn());
    boards.place("p", RECT);
    vi.advanceTimersByTime(UNLOAD_MS * 2);
    expect([boards.statusOf("p", "b-p"), lastPlace("p").rect]).toEqual(["live", RECT]);
  });
});

describe("the limit of boards", () => {
  it("ends the one that left the screen first", async () => {
    for (const panel of ["a", "b", "c"]) await open(panel);
    boards.leave("b");
    vi.advanceTimersByTime(1000);
    boards.leave("a");
    await open("d");
    expect(["a", "b", "c", "d"].map((panel) => boards.statusOf(panel, `b-${panel}`))).toEqual(["live", "off", "live", "live"]);
  });

  it("does not load one more when all are in view, until the user hides one", async () => {
    for (let i = 0; i < MAX_LIVE; i++) await open(`p${i}`);
    const load = await open("extra");
    expect([boards.statusOf("extra", "b-extra"), load.mock.calls.length]).toEqual(["full", 0]);
    boards.leave("p0");
    await boards.show("extra", "b-extra", load, { click: true });
    expect([boards.statusOf("extra", "b-extra"), boards.statusOf("p0", "b-p0")]).toEqual(["loading", "off"]);
  });
});

describe("a board that fails", () => {
  it("is hidden while it does not answer, and the user waits or ends it", async () => {
    await open("p");
    invoke.mockImplementation(async (command) => (command === "board_ping" ? false : null));
    await vi.advanceTimersByTimeAsync(PING_MS);
    expect([boards.statusOf("p", "b-p"), lastPlace("p").rect]).toEqual(["stuck", null]);
    boards.wait("p");
    expect([boards.statusOf("p", "b-p"), lastPlace("p").rect]).toEqual(["live", RECT]);
    await vi.advanceTimersByTimeAsync(PING_MS);
    boards.stop("p");
    expect([boards.statusOf("p", "b-p"), called("board_close").length]).toEqual(["ended", 1]);
  });

  it("is not asked twice at once, nor while it is out of view", async () => {
    await open("p");
    invoke.mockImplementation((command) => (command === "board_ping" ? new Promise(() => {}) : Promise.resolve(null)));
    await vi.advanceTimersByTimeAsync(PING_MS * 3);
    expect(called("board_ping")).toHaveLength(1);
    await open("q");
    boards.leave("q");
    await vi.advanceTimersByTimeAsync(PING_MS * 2);
    expect(called("board_ping").filter(({ panel }) => panel === "q")).toEqual([]);
  });

  it("says why it ended and does not start again by itself", async () => {
    const load = await open("p");
    tell("p", { kind: "ended", flood: true });
    expect([boards.statusOf("p", "b-p"), boards.whyOf("p")]).toEqual(["ended", "flood"]);
    await boards.show("p", "b-p", load);
    expect(load).toHaveBeenCalledTimes(1);
    await boards.show("p", "b-p", load, { click: true });
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("does not start again by itself after a long time out of view either", async () => {
    await open("other");
    const load = await open("p");
    boards.stop("p");
    boards.leave("p");
    vi.advanceTimersByTime(UNLOAD_MS * 2);
    await boards.show("p", "b-p", load);
    expect([boards.statusOf("p", "b-p"), load.mock.calls.length]).toEqual(["ended", 1]);
  });

  it("gets its fonts again only when they are others", async () => {
    await open("p");
    const fonts = [{ family: "C" }];
    boards.theme("css", fonts, "A,B");
    boards.theme("css", fonts, "C,B");
    boards.theme("css", fonts, "C,B");
    expect(called("board_theme").map((args) => args.fonts)).toEqual([[], fonts, []]);
  });

  it("is not asked whether it answers while the window is hidden", async () => {
    await open("p");
    vi.stubGlobal("document", { hidden: true });
    await vi.advanceTimersByTimeAsync(PING_MS);
    expect(called("board_ping")).toHaveLength(0);
    vi.unstubAllGlobals();
    await vi.advanceTimersByTimeAsync(PING_MS);
    expect(called("board_ping")).toHaveLength(1);
  });

  it("shows the error that kept it from loading", async () => {
    invoke.mockImplementation(async (command) => {
      if (command === "board_open") throw "no hay ventana";
    });
    await open("p");
    expect([boards.statusOf("p", "b-p"), boards.whyOf("p")]).toEqual(["ended", "no hay ventana"]);
    // It may open later, when nobody waits for it.
    expect(called("board_close")).toEqual([{ panel: "p", load: loadOf("p") }]);
  });

  it("is placed in order, and capy can add to its log", async () => {
    await open("p");
    const turns = called("board_place").map(({ turn }) => turn);
    expect(turns).toEqual([...new Set(turns)].sort((a, b) => a - b));
    boards.note("p", "x".repeat(900));
    boards.note("gone", "x");
    expect(boards.reportOf("p", "b-p").errors).toEqual(["x".repeat(500)]);
  });

  it("writes only in its own log, which starts again when it loads", async () => {
    await open("p");
    await open("q");
    tell("p", { kind: "message", message: { type: "error", text: "boom" } });
    tell("p", { kind: "message", message: { type: "open", path: "a.js" } });
    tell("gone", { kind: "message", message: { type: "error", text: "x" } });
    expect(["p", "q", "gone"].map((panel) => boards.reportOf(panel, `b-${panel}`).errors)).toEqual([["boom"], [], []]);
    expect(boards.reportOf("p", "another"), "not the ones of the board before").toEqual({ status: "asks", errors: [], why: "" });
    boards.stop("p");
    await boards.show("p", "b-p", async () => READ, { click: true });
    expect(boards.reportOf("p", "b-p")).toEqual({ status: "loading", errors: [], why: "" });
    tell("p", { kind: "ended", flood: true });
    expect(boards.reportOf("p", "b-p").why).toBe("flood");
    await boards.show("p", "b-p", async () => READ, { click: true });
    expect(boards.reportOf("p", "b-p")).toEqual({ status: "loading", errors: [], why: "" });
  });
});
