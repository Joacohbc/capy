// DOM events on a browser panel → what `browser_input` takes. Coordinates become CSS pixels of the
// page, which differ from the panel's when it is zoomed.

import { PAD } from "@/terminal/ime.js";

const PAD_CHAR = PAD[0];
const LINE_PIXELS = 40;
const BUTTONS = ["left", "middle", "right", "back", "forward"];

/** Alt 1, Ctrl 2, Meta 4, Shift 8: the bits of the DevTools protocol. */
export const modifiersOf = (e) => (e.altKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.metaKey ? 4 : 0) | (e.shiftKey ? 8 : 0);

const held = (buttons) => (buttons & 1 ? "left" : buttons & 2 ? "right" : buttons & 4 ? "middle" : "none");

export function mouseInput(action, e, rect, zoom = 1) {
  return {
    type: "mouse",
    action,
    x: (e.clientX - rect.left) / zoom,
    y: (e.clientY - rect.top) / zoom,
    button: action === "moved" ? held(e.buttons) : (BUTTONS[e.button] ?? "none"),
    buttons: e.buttons,
    clicks: action === "moved" ? 0 : Math.max(1, e.detail),
    modifiers: modifiersOf(e),
  };
}

/** Adds a wheel event to one not sent yet: a fast scroll sends one message per frame. */
export function wheelInput(e, rect, zoom = 1, pending = null) {
  const unit = e.deltaMode === 1 ? LINE_PIXELS : 1;
  return {
    type: "wheel",
    x: (e.clientX - rect.left) / zoom,
    y: (e.clientY - rect.top) / zoom,
    dx: (pending?.dx ?? 0) + (e.deltaX * unit) / zoom,
    dy: (pending?.dy ?? 0) + (e.deltaY * unit) / zoom,
    modifiers: modifiersOf(e),
  };
}

/** Keys an input method or a dead key is still composing: the text arrives when it ends. */
export const isComposing = (e) => e.isComposing || e.keyCode === 229 || ["Dead", "Process", "Unidentified", "Compose"].includes(e.key);

/** The text a key types, or null: shortcuts and named keys type nothing. */
function textOf(e) {
  if (e.key === "Enter") return "\r";
  // AltGr can come with Ctrl and Alt set (`@` on a Spanish layout) and still types.
  const altGr = e.getModifierState?.("AltGraph") ?? false;
  if (!altGr && (e.ctrlKey || e.altKey || e.metaKey)) return null;
  return [...e.key].length === 1 ? e.key : null;
}

export function keyInput(down, e) {
  const altGr = e.getModifierState?.("AltGraph") ?? false;
  return { type: "key", down, key: e.key, code: e.code, keyCode: e.keyCode, text: down ? textOf(e) : null, modifiers: modifiersOf(e) & (altGr ? ~3 : ~0), repeat: down && e.repeat };
}

/** Text and edits from the phone keyboard, which often sends no key event (`keyCode` 229). */
export function textInput(e) {
  if (!e || e.isComposing) return null;
  const value = String(e.target?.value ?? "").replaceAll(PAD_CHAR, "");
  const press = (name, keyCode, text = null, modifiers = 0) => [true, false].map((down) => ({ type: "key", down, key: name, code: name, keyCode, text: down ? text : null, modifiers, repeat: false }));
  const enter = () => press("Enter", 13, "\r");
  const deletion = /^delete(Content|Word|SoftLine|HardLine)(Backward|Forward)$/.exec(e.inputType ?? "");
  // By word with Ctrl, as on a keyboard; a whole line has no key that does it everywhere.
  if (deletion) return press(...(deletion[2] === "Forward" ? ["Delete", 46] : ["Backspace", 8]), null, deletion[1] === "Word" ? 2 : 0);
  switch (e.inputType) {
    case "insertText":
    case "insertCompositionText": {
      const text = value || (typeof e.data === "string" ? e.data : "");
      if (text === "\n") return enter();
      return text ? { type: "text", text } : null;
    }
    case "insertLineBreak":
    case "insertParagraph": {
      // A word that was still being composed, which the field loses after this.
      const text = value.replace(/\n$/, "");
      return text ? [{ type: "text", text }, ...enter()] : enter();
    }
    default:
      return null;
  }
}

/** Clipboard shortcuts, which need the system clipboard: "copy", "cut", "paste" or null. */
export function clipboardAction(e) {
  if (e.altKey || e.metaKey || !e.ctrlKey) return null;
  return { KeyC: "copy", KeyX: "cut", KeyV: "paste" }[e.code] ?? null;
}
