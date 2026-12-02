// Build mode keyboard (.docs/domain-model.md §6). Esc closes what is open on top of the toolbar
// (the structures menu, the name field), else leaves build mode at once; the stamp and the
// selection go away with it. Letters and digits pick tools by physical key (D8), so they sit in
// the same place on a US or ES keyboard.

/** @returns {"menu" | "naming" | "exit"} */
export function escapeAction({ menuOpen = false, naming = null } = {}) {
  if (menuOpen) return "menu";
  if (naming !== null) return "naming";
  return "exit";
}

/** Brush sizes, in the order the toolbar shows them; Digit1–Digit4 pick them. */
export const BRUSH_SIZES = [1, 2, 3, 5];

/** Physical key of each single-letter action; the tooltips show the letter from here. */
const LETTERS = { pencil: "KeyB", eraser: "KeyE", select: "KeyS", structures: "KeyT", eyedropper: "KeyI" };
const TOOLS = new Set(["pencil", "eraser", "select"]);
const BY_CODE = Object.fromEntries(Object.entries(LETTERS).map(([action, code]) => [code, action]));
const SIZE_KEYS = { Digit1: 0, Digit2: 1, Digit3: 2, Digit4: 3 };
const CYCLE = { BracketLeft: -1, BracketRight: 1 };

/** The shortcut letter shown in each toolbar button's tooltip. */
export const TOOL_KEYS = Object.fromEntries(Object.entries(LETTERS).map(([action, code]) => [action, code.slice(3)]));

/**
 * The builder action for a key press, or null. Keys with Ctrl/Alt/Meta belong to the app (undo
 * is handled apart); while the structure name is being typed every key goes to the field.
 */
export function buildKeyAction({ code, ctrlKey = false, altKey = false, metaKey = false }, { naming = null } = {}) {
  if (ctrlKey || altKey || metaKey || naming !== null) return null;
  const letter = BY_CODE[code];
  if (TOOLS.has(letter)) return { type: "tool", tool: letter };
  if (letter) return { type: letter };
  if (code in SIZE_KEYS) return { type: "size", size: BRUSH_SIZES[SIZE_KEYS[code]] };
  if (CYCLE[code]) return { type: "cycle", delta: CYCLE[code] };
  return null;
}

/** The tile `delta` steps from `current` in the palette, wrapping around; the first one if `current` is gone. */
export function cycleTile(kinds, current, delta) {
  if (!kinds.length) return null;
  const at = kinds.indexOf(current);
  if (at < 0) return kinds[0];
  return kinds[(at + delta + kinds.length) % kinds.length];
}
