// Keyboard shortcuts resolved by physical key (`KeyboardEvent.code`), so bindings behave the same
// on US and ES layouts. Chords are normalized as "ctrl+alt+shift+<key>".

const NAMED = {
  ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down",
  Enter: "enter", NumpadEnter: "enter", Backspace: "backspace", Tab: "tab", Escape: "escape",
  PageUp: "pageup", PageDown: "pagedown", Home: "home", End: "end", Delete: "delete", Insert: "insert",
  Space: "space", Backslash: "\\", Equal: "=", Minus: "-", BracketLeft: "[", BracketRight: "]",
  Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", Backquote: "`",
};

const MODIFIERS = ["ctrl", "alt", "shift"];

export function keyName(code) {
  if (!code) return null;
  if (code.startsWith("Key")) return code.slice(3).toLowerCase();
  if (code.startsWith("Digit")) return code.slice(5);
  if (/^F\d{1,2}$/.test(code)) return code.toLowerCase();
  return NAMED[code] ?? null;
}

export function chordFromEvent(e) {
  const key = keyName(e.code);
  if (!key) return null;
  const mods = [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift"].filter(Boolean);
  return [...mods, key].join("+");
}

export function normalizeChord(text) {
  const parts = text.toLowerCase().split("+").map((p) => p.trim()).filter(Boolean);
  const key = parts.pop();
  const alias = { arrowleft: "left", arrowright: "right", arrowup: "up", arrowdown: "down", return: "enter", esc: "escape", pgup: "pageup", pgdn: "pagedown", control: "ctrl" };
  const mods = MODIFIERS.filter((m) => parts.map((p) => alias[p] ?? p).includes(m));
  return [...mods, alias[key] ?? key].join("+");
}

/** Human label for menus and the palette, e.g. "Ctrl+Shift+P". */
export function chordLabel(chord) {
  return chord
    .split("+")
    .map((p) => ({ ctrl: "Ctrl", alt: "Alt", shift: "Shift", left: "←", right: "→", up: "↑", down: "↓", enter: "Enter", backspace: "Backspace", pageup: "PgUp", pagedown: "PgDn", escape: "Esc", tab: "Tab", space: "Space" })[p] ?? p.toUpperCase())
    .join("+");
}

export const DEFAULT_BINDINGS = [
  { key: "alt+left", command: "pane.focus.left" },
  { key: "alt+right", command: "pane.focus.right" },
  { key: "alt+up", command: "pane.focus.up" },
  { key: "alt+down", command: "pane.focus.down" },
  { key: "alt+shift+left", command: "pane.swap.left" },
  { key: "alt+shift+right", command: "pane.swap.right" },
  { key: "alt+shift+up", command: "pane.swap.up" },
  { key: "alt+shift+down", command: "pane.swap.down" },
  { key: "alt+n", command: "pane.newTerminal" },
  { key: "ctrl+`", command: "pane.newTerminal" },
  { key: "alt+shift+enter", command: "pane.duplicate" },
  { key: "alt+shift+backspace", command: "pane.close" },
  { key: "alt+\\", command: "pane.zoom" },
  { key: "alt+=", command: "pane.resizeMode" },
  { key: "left", command: "pane.resize.left", when: "resizeMode" },
  { key: "right", command: "pane.resize.right", when: "resizeMode" },
  { key: "up", command: "pane.resize.up", when: "resizeMode" },
  { key: "down", command: "pane.resize.down", when: "resizeMode" },
  { key: "escape", command: "pane.resizeMode.exit", when: "resizeMode" },
  { key: "enter", command: "pane.resizeMode.exit", when: "resizeMode" },
  { key: "ctrl+t", command: "tab.new" },
  { key: "ctrl+w", command: "tab.close" },
  { key: "ctrl+shift+t", command: "tab.reopen" },
  { key: "ctrl+tab", command: "tab.mruNext" },
  { key: "ctrl+shift+tab", command: "tab.mruPrevious" },
  ...Array.from({ length: 9 }, (_, i) => ({ key: `ctrl+${i + 1}`, command: `tab.goto.${i + 1}` })),
  { key: "ctrl+shift+n", command: "space.new" },
  { key: "ctrl+pageup", command: "space.previous" },
  { key: "ctrl+pagedown", command: "space.next" },
  { key: "ctrl+shift+p", command: "palette.open" },
  { key: "ctrl+shift+o", command: "palette.switch" },
  { key: "ctrl+shift+r", command: "palette.run" },
  { key: "ctrl+p", command: "palette.files" },
  { key: "ctrl+shift+f", command: "search.open" },
  { key: "ctrl+shift+e", command: "sidebar.left.toggle" },
  { key: "ctrl+shift+g", command: "sidebar.right.toggle" },
  { key: "ctrl+shift+a", command: "agents.open" },
  { key: "ctrl+shift+b", command: "nav.toggle" },
  { key: "ctrl+shift+m", command: "mode.toggle" },
  { key: "ctrl+shift+w", command: "agents.nextWaiting" },
  { key: "ctrl+alt+shift+k", command: "terminal.togglePassthrough", passthrough: true },
];

/**
 * Chords a browser keeps for itself (tabs and windows): a page never receives them, so in
 * capy-web they are not bound and their commands stay reachable from the palette.
 */
export const BROWSER_RESERVED = Object.freeze(new Set([
  "ctrl+w", "ctrl+shift+w", "ctrl+t", "ctrl+shift+t", "ctrl+n", "ctrl+shift+n",
  "ctrl+tab", "ctrl+shift+tab", "ctrl+pageup", "ctrl+pagedown",
  ...Array.from({ length: 9 }, (_, i) => `ctrl+${i + 1}`),
]));

function matchesWhen(when, ctx) {
  if (!when) return !ctx.resizeMode;
  if (when.startsWith("!")) return !ctx[when.slice(1)] && !ctx.resizeMode;
  return Boolean(ctx[when]);
}

export class Keymap {
  /** `reserved`: chords left unbound (the browser's, see `BROWSER_RESERVED`). */
  constructor(bindings = DEFAULT_BINDINGS, overrides = [], reserved = null) {
    const merged = new Map();
    for (const b of [...bindings, ...overrides]) {
      const key = normalizeChord(b.key);
      if (reserved?.has(key)) continue;
      const slot = `${key}|${b.when ?? ""}`;
      if (b.command === "-" || !b.command) merged.delete(slot);
      else merged.set(slot, { ...b, key });
    }
    this.bindings = [...merged.values()];
  }

  resolve(chord, ctx = {}) {
    if (!chord) return null;
    for (const b of this.bindings) {
      if (b.key !== chord || !matchesWhen(b.when, ctx)) continue;
      if (ctx.passthrough && ctx.terminalFocus && !b.passthrough) continue;
      return b.command;
    }
    return null;
  }

  /** First chord bound to a command, for labels in menus and the palette. */
  chordFor(command) {
    return this.bindings.find((b) => b.command === command)?.key ?? null;
  }

  conflicts() {
    const seen = new Map();
    const out = [];
    for (const b of this.bindings) {
      const slot = `${b.key}|${b.when ?? ""}`;
      if (seen.has(slot) && seen.get(slot) !== b.command) out.push({ key: b.key, commands: [seen.get(slot), b.command] });
      seen.set(slot, b.command);
    }
    return out;
  }
}

/** Accepts keys.json either as `{ "bindings": [...] }`, a plain array, or a `{ "<chord>": "<command>" }` map. */
export function parseKeysJson(json) {
  if (!json) return [];
  if (Array.isArray(json)) return json;
  if (Array.isArray(json.bindings)) return json.bindings;
  return Object.entries(json).map(([key, command]) => ({ key, command }));
}
