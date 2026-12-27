// Touch gestures and the key bar of the terminal in capy-web.

/** Keys of the bar above the phone keyboard, which has none of them. */
export const TOUCH_KEYS = [
  { id: "esc", label: "Esc", key: "Escape" },
  { id: "tab", label: "Tab", key: "Tab" },
  { id: "ctrl", label: "Ctrl", modifier: "ctrl" },
  { id: "up", icon: "up", key: "ArrowUp" },
  { id: "down", icon: "down", key: "ArrowDown" },
  { id: "left", icon: "chevronLeft", key: "ArrowLeft" },
  { id: "right", icon: "chevronRight", key: "ArrowRight" },
  { id: "enter", label: "⏎", key: "Enter" },
  { id: "alt", label: "Alt", modifier: "alt" },
  { id: "interrupt", label: "^C", key: "c", ctrl: true },
  { id: "backtab", label: "⇧Tab", key: "Tab", shift: true },
];

const DRAG_THRESHOLD_PX = 8;

export const NO_MODIFIERS = Object.freeze({ ctrl: false, alt: false });

/** The event `encodeKey` expects, with the bar's one-shot modifiers applied. */
export function keyEvent({ key, ctrl = false, shift = false }, armed = NO_MODIFIERS) {
  return { key, ctrlKey: ctrl || armed.ctrl, altKey: armed.alt, shiftKey: shift, metaKey: false, isComposing: false };
}

/**
 * The key an armed modifier applies to in what the phone keyboard inserted, or null: only a single
 * character (or its Enter) is a key; a longer text is typed or pasted as it is.
 */
export function armedKey(insert, armed) {
  if (armed === NO_MODIFIERS) return null;
  if (insert === "\n") return keyEvent({ key: "Enter" }, armed);
  return Array.from(insert).length === 1 ? keyEvent({ key: insert }, armed) : null;
}

/** One finger dragging over the terminal: pixels to scroll, with the sign of a wheel. */
export class TouchScroll {
  #id = null;
  #y = 0;
  #dragging = false;

  start(id, y) {
    // A second finger is a pinch, not a scroll.
    if (this.#id !== null) return this.end();
    this.#id = id;
    this.#y = y;
    this.#dragging = false;
  }

  move(id, y) {
    if (id !== this.#id) return 0;
    const delta = this.#y - y;
    if (!this.#dragging && Math.abs(delta) < DRAG_THRESHOLD_PX) return 0;
    this.#dragging = true;
    this.#y = y;
    return delta;
  }

  end() {
    this.#id = null;
    this.#dragging = false;
  }
}
