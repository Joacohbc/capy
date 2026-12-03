import { MODE_SGR_MOUSE } from "@/terminal/frame.js";

export const BUTTON_LEFT = 0;
export const BUTTON_MIDDLE = 1;
export const BUTTON_RIGHT = 2;
export const WHEEL_UP = 64;
export const WHEEL_DOWN = 65;

/**
 * Encodes a mouse report. `kind` is "press", "release", "drag" (motion with `button` held) or
 * "move" (motion with no button, for any-event tracking); col/row are 0-based cells.
 * Uses SGR (1006) when enabled, otherwise the legacy X10 encoding (limited to 223 cells).
 */
export function encodeMouse({ kind, button, col, row, shift = false, alt = false, ctrl = false }, modes) {
  const base = kind === "move" ? 3 : button;
  const motion = kind === "drag" || kind === "move" ? 32 : 0;
  let code = base + (shift ? 4 : 0) + (alt ? 8 : 0) + (ctrl ? 16 : 0) + motion;
  if (modes & MODE_SGR_MOUSE) {
    return `\x1b[<${code};${col + 1};${row + 1}${kind === "release" ? "m" : "M"}`;
  }
  if (col > 222 || row > 222) return null;
  if (kind === "release") code = 3 + (code & ~3);
  return "\x1b[M" + String.fromCharCode(32 + code, 33 + col, 33 + row);
}
