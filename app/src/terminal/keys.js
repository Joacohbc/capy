import { MODE_APP_CURSOR } from "@/terminal/frame.js";

const CURSOR = { ArrowUp: "A", ArrowDown: "B", ArrowRight: "C", ArrowLeft: "D", Home: "H", End: "F" };
const TILDE = { Insert: 2, Delete: 3, PageUp: 5, PageDown: 6, F5: 15, F6: 17, F7: 18, F8: 19, F9: 20, F10: 21, F11: 23, F12: 24 };
const SS3 = { F1: "P", F2: "Q", F3: "R", F4: "S" };
const CTRL_SYMBOLS = { " ": "\x00", "@": "\x00", "[": "\x1b", "\\": "\x1c", "]": "\x1d", "^": "\x1e", "_": "\x1f", "/": "\x1f", "?": "\x7f" };

function modifierParam(e) {
  return 1 + (e.shiftKey ? 1 : 0) + (e.altKey ? 2 : 0) + (e.ctrlKey ? 4 : 0);
}

/**
 * Encodes a keydown into the bytes a terminal app expects (xterm conventions), or null when the
 * key should be left to the text input (plain printable characters, dead keys, IME).
 */
export function encodeKey(e, modes = 0) {
  if (e.metaKey || e.isComposing || e.key === "Dead" || e.key === "Process") return null;
  const mod = modifierParam(e);

  if (CURSOR[e.key]) {
    const final = CURSOR[e.key];
    if (mod > 1) return `\x1b[1;${mod}${final}`;
    return modes & MODE_APP_CURSOR ? `\x1bO${final}` : `\x1b[${final}`;
  }
  if (TILDE[e.key] !== undefined) return mod > 1 ? `\x1b[${TILDE[e.key]};${mod}~` : `\x1b[${TILDE[e.key]}~`;
  if (SS3[e.key]) return mod > 1 ? `\x1b[1;${mod}${SS3[e.key]}` : `\x1bO${SS3[e.key]}`;

  switch (e.key) {
    case "Enter": return e.altKey ? "\x1b\r" : "\r";
    case "Tab": return e.shiftKey ? "\x1b[Z" : "\t";
    case "Escape": return "\x1b";
    case "Backspace": return e.ctrlKey ? "\x08" : e.altKey ? "\x1b\x7f" : "\x7f";
  }

  if (e.key.length !== 1) return null;
  if (e.ctrlKey && !e.altKey) {
    const upper = e.key.toUpperCase();
    if (upper >= "A" && upper <= "Z") return String.fromCharCode(upper.charCodeAt(0) - 64);
    return CTRL_SYMBOLS[e.key] ?? null;
  }
  if (e.altKey && !e.ctrlKey) return "\x1b" + e.key;
  return null;
}

/** Wraps pasted text for apps that enabled bracketed paste; strips the end marker to prevent escapes. */
export function encodePaste(text, bracketed) {
  const normalized = text.replace(/\r?\n/g, "\r");
  if (!bracketed) return normalized;
  // Removing the end marker once can join a nested one ("\x1b[20\x1b[201~1~"): repeat until
  // none is left, or pasted text could end the paste early and run what follows.
  let body = normalized;
  while (body.includes("\x1b[201~")) body = body.replaceAll("\x1b[201~", "");
  return "\x1b[200~" + body + "\x1b[201~";
}

/**
 * Whether a paste must be confirmed first: without bracketed paste any line break (\n or a
 * bare \r) reaches the shell as Enter and runs what came before it.
 */
export function pasteNeedsConfirm(text, bracketed) {
  return !bracketed && /[\r\n]/.test(text);
}

/**
 * Plain Ctrl+V in an agent running on an SSH space: capy uploads a clipboard image there and
 * pastes its path, since the remote agent cannot read the local clipboard. Shells and editors
 * (no agent) keep receiving the raw ^V.
 */
export function wantsRemoteImagePaste(e, { remote, agent }) {
  return Boolean(remote && agent) && e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey && e.code === "KeyV";
}
