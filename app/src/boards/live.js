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

  /** Errors of the code of a board since it loaded, which its agent reads. */
  logOf(panel) {
    return this.#boards.get(panel)?.log ?? [];
  }

  /** The panel is on the screen. `load` gives the document. `click`: the user asked for it. */
  async show(panel, id, load, { click = false } = {}) {
    const known = this.#boards.get(panel);
    if (known && known.id !== id) this.close(panel);
    const board = this.#boards.get(panel) ?? { id, status: this.statusOf(panel, id), log: [], rect: null, zoom: 1, leftAt: null };
    this.#boards.set(panel, board);
    board.leftAt = null;
    if (["loading", "live", "stuck"].includes(board.status)) return;
    if (!click && board.status !== "off") return;
    this.#opened.add(id);
    if (!this.#makeRoom(panel)) return this.#set(panel, board, "full");
    board.log = [];
    this.#set(panel, board, "loading");
    try {
      const document = await load();
      if (this.#boards.get(panel) !== board) return;
      await this.#invoke("board_open", { panel, document });
      if (this.#boards.get(panel) !== board) return void this.#invoke("board_close", { panel }).catch(() => {});
      if (board.leftAt === null) this.#send(panel, board);
      this.#watch();
    } catch (e) {
      board.why = String(e?.message ?? e);
      this.#set(panel, board, "ended");
    }
  }

  place(panel, rect, zoom = 1) {
    const board = this.#boards.get(panel);
    if (!board) return;
    Object.assign(board, { rect, zoom });
    if (this.#isRunning(board)) this.#send(panel, board);
  }

  /** The panel left the screen. */
  leave(panel) {
    const board = this.#boards.get(panel);
    if (!board) return;
    this.place(panel, null, board.zoom);
    board.leftAt = Date.now();
    this.#watch();
  }

  theme(css) {
    for (const [panel, board] of this.#boards) if (this.#isRunning(board)) this.#invoke("board_theme", { panel, css }).catch(() => {});
  }

  /** Ends the board. It loads again when the panel is shown. */
  close(panel) {
    const board = this.#boards.get(panel);
    if (!board) return;
    this.#boards.delete(panel);
    if (this.#isRunning(board)) this.#invoke("board_close", { panel }).catch(() => {});
    this.#onChange();
  }

  /** Ends the ones whose panel is gone. */
  keep(panels) {
    for (const panel of [...this.#boards.keys()]) if (!panels.has(panel)) this.close(panel);
  }

  /** The user gives up on a board that does not answer. */
  stop(panel) {
    const board = this.#boards.get(panel);
    if (!board) return;
    this.#invoke("board_close", { panel }).catch(() => {});
    board.why = "";
    this.#set(panel, board, "ended");
  }

  /** The user gives it more time. */
  wait(panel) {
    const board = this.#boards.get(panel);
    if (board?.status === "stuck") this.#set(panel, board, "live");
  }

  /** What the native side tells: `{ panel, kind, … }`. */
  receive({ panel, kind, message, flood }) {
    const board = this.#boards.get(panel);
    if (!board) return;
    if (kind === "message" && message.type === "error") board.log = [...board.log, message.text];
    if (kind === "ready" && board.status === "loading") this.#set(panel, board, "live");
    if (kind === "ended" && this.#isRunning(board)) {
      this.#invoke("board_close", { panel }).catch(() => {});
      board.why = flood ? "flood" : "";
      this.#set(panel, board, "ended");
    }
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
    const rect = board.status === "live" ? board.rect : null;
    this.#invoke("board_place", { panel, rect, zoom: board.zoom }).catch(() => {});
  }

  #watch() {
    this.#timer ??= setInterval(() => this.#check(), PING_MS);
  }

  #check() {
    const now = Date.now();
    for (const [panel, board] of [...this.#boards]) {
      if (board.leftAt !== null && now - board.leftAt >= UNLOAD_MS) this.close(panel);
      else if (board.leftAt === null && ["loading", "live"].includes(board.status)) this.#ping(panel, board);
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
