// The boards that are running in this window: which ones, for how long and whether they answer.
// A view costs a process of its own, so there are few and they end soon after leaving the screen.

/** Views alive at once. */
export const MAX_LIVE = 3;
/** Out of view for this long, a board ends. */
export const UNLOAD_MS = 30_000;
export const PING_MS = 5000;

/**
 * `status` of a board: `off` (never loaded, or unloaded), `asks` (waits for a click: it is from
 * before capy started, or its process ended), `full` (three others are in view), `loading`,
 * `live`, `stuck` (it does not answer) or `ended`, with `why` it did.
 */
export class LiveBoards {
  #invoke;
  #onChange;
  #boards = new Map();
  #opened = new Set();
  /** Where each panel is, which it may tell before its board loads. */
  #places = new Map();
  /** Grows with each load, also after the page loads again. */
  #loads = Date.now();
  #turns = 0;
  #timer = null;

  constructor({ invoke, onChange = () => {} }) {
    this.#invoke = invoke;
    this.#onChange = onChange;
  }

  /** An agent opened it in this window, so it may run without asking. */
  allow(id) {
    this.#opened.add(id);
  }

  statusOf(panel, id) {
    const board = this.#boards.get(panel);
    if (board?.id === id) return board.status;
    return this.#opened.has(id) ? "off" : "asks";
  }

  /** Why it ended: `flood`, the error that kept it from loading, or nothing. */
  whyOf(panel) {
    return this.#boards.get(panel)?.why ?? "";
  }

  /** Adds to what its agent reads something the board did not write. */
  note(panel, text) {
    const board = this.#boards.get(panel);
    if (board && board.log.length < 200) board.log = [...board.log, text.slice(0, 500)];
  }

  /** What its agent reads: the errors of its code since it loaded, and whether it runs. */
  reportOf(panel, id) {
    const board = this.#boards.get(panel);
    return { status: this.statusOf(panel, id), errors: board?.id === id ? board.log : [], why: board?.id === id ? (board.why ?? "") : "" };
  }

  /** The panel is on the screen. `read` gives `{ document, fonts, families }`. `click`: the user asked for it. */
  async show(panel, id, read, { click = false } = {}) {
    this.take(panel, id);
    const board = this.#boards.get(panel) ?? { id, status: this.statusOf(panel, id), log: [], load: 0, leftAt: null };
    this.#boards.set(panel, board);
    board.leftAt = null;
    if (["loading", "live", "stuck"].includes(board.status)) return;
    if (!click && board.status !== "off") return;
    this.#opened.add(id);
    if (!this.#makeRoom(panel)) return this.#set(panel, board, "full");
    board.log = [];
    board.why = "";
    const load = (board.load = ++this.#loads);
    const isLast = () => this.#boards.get(panel) === board && board.load === load && this.#isRunning(board);
    this.#set(panel, board, "loading");
    try {
      const { document, fonts, families } = await read();
      if (!isLast()) return;
      board.families = families;
      await this.#invoke("board_open", { panel, load, document, fonts });
      if (!isLast()) return this.#end(panel, load);
      if (board.leftAt === null) this.#send(panel, board);
      this.#watch();
    } catch (e) {
      if (!isLast()) return;
      // The window may only be late, and open it after all.
      this.#end(panel, load);
      board.why = String(e?.message ?? e);
      this.#set(panel, board, "ended");
    }
  }

  place(panel, rect, zoom = 1) {
    this.#places.set(panel, { rect, zoom });
    const board = this.#boards.get(panel);
    if (board) this.#send(panel, board);
  }

  /** The panel left the screen. */
  leave(panel) {
    this.place(panel, null, this.#places.get(panel)?.zoom);
    const board = this.#boards.get(panel);
    if (!board) return;
    board.leftAt = Date.now();
    this.#watch();
  }

  /** The look of capy changed. Fonts weigh megabytes, so they go only to a board that has others. */
  theme(css, fonts, families) {
    for (const [panel, board] of this.#boards) {
      if (!this.#isRunning(board)) continue;
      this.#invoke("board_theme", { panel, css, fonts: board.families === families ? [] : fonts }).catch(() => {});
      board.families = families;
    }
  }

  /** The panel has this board now: the one it had before would be over it. */
  take(panel, id) {
    const board = this.#boards.get(panel);
    if (board && board.id !== id) this.close(panel);
  }

  /** Ends the board. It loads again when the panel is shown. */
  close(panel) {
    const board = this.#boards.get(panel);
    if (!board) return;
    this.#boards.delete(panel);
    if (this.#isRunning(board)) this.#end(panel, board.load);
    this.#onChange();
  }

  /** Ends the ones whose panel is gone. */
  keep(panels) {
    for (const panel of [...this.#boards.keys()]) if (!panels.has(panel)) this.close(panel);
    for (const panel of [...this.#places.keys()]) if (!panels.has(panel)) this.#places.delete(panel);
  }

  /** The user gives up on a board that does not answer. */
  stop(panel) {
    const board = this.#boards.get(panel);
    if (!board) return;
    this.#end(panel, board.load);
    board.why = "";
    this.#set(panel, board, "ended");
  }

  /** The user gives it more time. */
  wait(panel) {
    const board = this.#boards.get(panel);
    if (board?.status === "stuck") this.#set(panel, board, "live");
  }

  /** What the native side tells: `{ panel, load, kind, … }`. Whether it is of the board that is there now. */
  receive({ panel, load, kind, message, flood }) {
    const board = this.#boards.get(panel);
    if (!board || board.load !== load || !this.#isRunning(board)) return false;
    if (kind === "message" && message.type === "error") board.log = [...board.log, message.text];
    if (kind === "ready" && board.status === "loading") this.#set(panel, board, "live");
    if (kind === "ended") {
      this.#end(panel, load);
      board.why = flood ? "flood" : "";
      this.#set(panel, board, "ended");
    }
    return true;
  }

  #end(panel, load) {
    this.#invoke("board_close", { panel, load }).catch(() => {});
  }

  #isRunning(board) {
    return ["loading", "live", "stuck"].includes(board.status);
  }

  /** Whether one more can load, after ending the one that has been out of view the longest. */
  #makeRoom(panel) {
    const others = [...this.#boards].filter(([other, board]) => other !== panel && this.#isRunning(board));
    if (others.length < MAX_LIVE) return true;
    const [oldest] = others.filter(([, board]) => board.leftAt !== null).sort(([, a], [, b]) => a.leftAt - b.leftAt);
    if (oldest) this.close(oldest[0]);
    return Boolean(oldest);
  }

  #set(panel, board, status) {
    board.status = status;
    // Its place says it: a message covers the gap when the board cannot be used.
    if (status !== "loading") this.#send(panel, board);
    this.#onChange();
  }

  #send(panel, board) {
    if (!this.#isRunning(board)) return;
    const { rect = null, zoom = 1 } = this.#places.get(panel) ?? {};
    this.#invoke("board_place", { panel, rect: board.status === "live" ? rect : null, zoom, turn: ++this.#turns }).catch(() => {});
  }

  #watch() {
    this.#timer ??= setInterval(() => this.#check(), PING_MS);
  }

  #check() {
    const now = Date.now();
    for (const [panel, board] of [...this.#boards]) {
      if (!this.#isRunning(board)) continue;
      if (board.leftAt !== null && now - board.leftAt >= UNLOAD_MS) this.close(panel);
      else if (board.leftAt === null && board.status !== "stuck" && !globalThis.document?.hidden) this.#ping(panel, board);
    }
    if (![...this.#boards.values()].some((board) => this.#isRunning(board))) {
      clearInterval(this.#timer);
      this.#timer = null;
    }
  }

  async #ping(panel, board) {
    if (board.isAsked) return;
    board.isAsked = true;
    const answers = await this.#invoke("board_ping", { panel }).catch(() => null);
    board.isAsked = false;
    if (answers === false && this.#boards.get(panel) === board && this.#isRunning(board)) this.#set(panel, board, "stuck");
  }
}
