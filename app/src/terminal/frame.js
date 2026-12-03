export const MODE_CURSOR_VISIBLE = 1 << 0;
export const MODE_APP_CURSOR = 1 << 1;
export const MODE_BRACKETED_PASTE = 1 << 2;
export const MODE_ALT_SCREEN = 1 << 3;
export const MODE_MOUSE = 1 << 4;
export const MODE_SGR_MOUSE = 1 << 5;
export const MODE_APP_KEYPAD = 1 << 6;
export const MODE_FOCUS_EVENTS = 1 << 7;
export const MODE_MOUSE_DRAG = 1 << 8;
export const MODE_MOUSE_MOTION = 1 << 9;

export const STYLE_BOLD = 1 << 0;
export const STYLE_ITALIC = 1 << 1;
export const STYLE_UNDERLINE = 1 << 2;
export const STYLE_STRIKE = 1 << 3;
export const STYLE_SELECTED = 1 << 4;

export const COLOR_DEFAULT_FG = 0x01000000;
export const COLOR_DEFAULT_BG = 0x02000000;
export const COLOR_ANSI = 0x03000000;
export const COLOR_DIM = 0x10000000;

const decoder = new TextDecoder();

/** Decodes the binary frame produced by `capy-term` (see crates/capy-term/src/frame.rs). */
export function decodeFrame(buffer) {
  const view = new DataView(buffer);
  const bytes = new Uint8Array(buffer);
  let o = 0;
  const u16 = () => { const v = view.getUint16(o, true); o += 2; return v; };
  const u32 = () => { const v = view.getUint32(o, true); o += 4; return v; };

  const frame = {
    cols: u16(),
    rows: u16(),
    cursor: { col: u16(), row: u16() },
    modes: u16(),
    displayOffset: u32(),
    history: u32(),
    lines: [],
  };
  const count = u16();
  for (let i = 0; i < count; i++) {
    const index = u16();
    const runCount = u16();
    const runs = new Array(runCount);
    for (let r = 0; r < runCount; r++) {
      const fg = u32();
      const bg = u32();
      const style = bytes[o++];
      const len = u16();
      runs[r] = { fg, bg, style, text: decoder.decode(bytes.subarray(o, o + len)) };
      o += len;
    }
    frame.lines.push({ index, runs });
  }
  // A daemon older than the links block ends here: `links: null` tells "unknown" from "none".
  frame.links = null;
  if (o < bytes.length) {
    frame.links = [];
    const linkCount = u16();
    for (let i = 0; i < linkCount; i++) {
      const row = u16();
      const col = u16();
      const end = u16();
      const len = u16();
      frame.links.push({ row, col, end, uri: decoder.decode(bytes.subarray(o, o + len)) });
      o += len;
    }
  }
  return frame;
}

/** Number of terminal cells a run occupies (wide chars take two). */
export function runWidth(text) {
  let width = 0;
  for (const ch of text) width += isWide(ch.codePointAt(0)) ? 2 : 1;
  return width;
}

function isWide(cp) {
  return (
    (cp >= 0x1100 && cp <= 0x115f) ||
    (cp >= 0x2e80 && cp <= 0xa4cf && cp !== 0x303f) ||
    (cp >= 0xac00 && cp <= 0xd7a3) ||
    (cp >= 0xf900 && cp <= 0xfaff) ||
    (cp >= 0xfe30 && cp <= 0xfe4f) ||
    (cp >= 0xff00 && cp <= 0xff60) ||
    (cp >= 0xffe0 && cp <= 0xffe6) ||
    (cp >= 0x1f300 && cp <= 0x1f64f) ||
    (cp >= 0x1f900 && cp <= 0x1f9ff) ||
    (cp >= 0x20000 && cp <= 0x3fffd)
  );
}
