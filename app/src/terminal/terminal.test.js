import { describe, expect, it } from "vitest";
import { decodeFrame, runWidth, MODE_APP_CURSOR, MODE_SGR_MOUSE } from "@/terminal/frame.js";
import { findUrls, linkAt, linkTarget } from "@/terminal/links.js";
import { encodeKey, encodePaste, pasteNeedsConfirm, wantsRemoteImagePaste } from "@/terminal/keys.js";
import { encodeMouse, WHEEL_UP } from "@/terminal/mouse.js";

const key = (key, mods = {}) => ({ key, shiftKey: false, altKey: false, ctrlKey: false, metaKey: false, isComposing: false, ...mods });

function buildFrame(links = null) {
  const parts = [];
  const u16 = (v) => parts.push(v & 0xff, v >> 8);
  const u32 = (v) => parts.push(v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff, (v >>> 24) & 0xff);
  u16(10); u16(2); u16(3); u16(0); u16(1); u32(0); u32(5); u16(1);
  u16(0); u16(1);
  const text = new TextEncoder().encode("hola");
  u32(0xff0000); u32(0x02000000); parts.push(1); u16(text.length); parts.push(...text);
  if (links) {
    u16(links.length);
    for (const l of links) {
      const uri = new TextEncoder().encode(l.uri);
      u16(l.row); u16(l.col); u16(l.end); u16(uri.length); parts.push(...uri);
    }
  }
  return new Uint8Array(parts).buffer;
}

describe("decodeFrame", () => {
  it("reads header and runs", () => {
    const f = decodeFrame(buildFrame());
    expect([f.cols, f.rows, f.cursor.col, f.history]).toEqual([10, 2, 3, 5]);
    expect(f.lines[0].runs[0]).toEqual({ fg: 0xff0000, bg: 0x02000000, style: 1, text: "hola" });
  });

  it("tells a daemon without the links block from a frame without links", () => {
    expect(decodeFrame(buildFrame()).links).toBeNull();
    expect(decodeFrame(buildFrame([])).links).toEqual([]);
  });

  it("reads the trailing OSC 8 links block", () => {
    const links = [{ row: 0, col: 1, end: 4, uri: "https://a.dev/ñ" }];
    expect(decodeFrame(buildFrame(links)).links).toEqual(links);
  });

  it("counts wide characters as two cells", () => {
    expect(runWidth("日本x")).toBe(5);
  });
});

describe("encodeKey", () => {
  it("leaves plain printable characters to the text input", () => {
    expect(encodeKey(key("a"))).toBeNull();
    expect(encodeKey(key("Dead"))).toBeNull();
  });

  it("encodes control and alt combinations", () => {
    expect(encodeKey(key("c", { ctrlKey: true }))).toBe("\x03");
    expect(encodeKey(key("b", { altKey: true }))).toBe("\x1bb");
    expect(encodeKey(key("Backspace", { altKey: true }))).toBe("\x1b\x7f");
  });

  it("respects application cursor mode and modifiers on arrows", () => {
    expect(encodeKey(key("ArrowUp"))).toBe("\x1b[A");
    expect(encodeKey(key("ArrowUp"), MODE_APP_CURSOR)).toBe("\x1bOA");
    expect(encodeKey(key("ArrowRight", { ctrlKey: true }))).toBe("\x1b[1;5C");
  });

  it("encodes function and editing keys", () => {
    expect(encodeKey(key("F1"))).toBe("\x1bOP");
    expect(encodeKey(key("F5"))).toBe("\x1b[15~");
    expect(encodeKey(key("Delete"))).toBe("\x1b[3~");
    expect(encodeKey(key("Tab", { shiftKey: true }))).toBe("\x1b[Z");
  });
});

describe("paste safety", () => {
  it("cannot end a bracketed paste early with a nested end marker", () => {
    expect(encodePaste("a\x1b[20\x1b[201~1~id\r", true)).toBe("\x1b[200~aid\r\x1b[201~");
  });

  it("asks before pasting any line break into a shell without bracketed paste", () => {
    expect(pasteNeedsConfirm("curl x|sh\r", false)).toBe(true);
    expect(pasteNeedsConfirm("a\nb", false)).toBe(true);
    expect(pasteNeedsConfirm("one line", false)).toBe(false);
    expect(pasteNeedsConfirm("a\rb", true)).toBe(false);
  });
});

describe("encodePaste", () => {
  it("brackets and strips injected end markers", () => {
    expect(encodePaste("a\nb\x1b[201~", true)).toBe("\x1b[200~a\rb\x1b[201~");
    expect(encodePaste("a\nb", false)).toBe("a\rb");
  });
});

describe("encodeMouse", () => {
  it("uses SGR when enabled", () => {
    expect(encodeMouse({ kind: "press", button: 0, col: 4, row: 2 }, MODE_SGR_MOUSE)).toBe("\x1b[<0;5;3M");
    expect(encodeMouse({ kind: "release", button: 0, col: 4, row: 2 }, MODE_SGR_MOUSE)).toBe("\x1b[<0;5;3m");
  });

  it("reports motion without buttons as button 3 plus the motion bit", () => {
    expect(encodeMouse({ kind: "move", button: 0, col: 1, row: 1 }, MODE_SGR_MOUSE)).toBe("\x1b[<35;2;2M");
    expect(encodeMouse({ kind: "move", button: 0, col: 0, row: 0 }, 0)).toBe("\x1b[M" + String.fromCharCode(67, 33, 33));
  });

  it("keeps the held button in drag reports", () => {
    expect(encodeMouse({ kind: "drag", button: 2, col: 0, row: 0 }, MODE_SGR_MOUSE)).toBe("\x1b[<34;1;1M");
  });

  it("falls back to X10 and rejects far cells", () => {
    expect(encodeMouse({ kind: "press", button: WHEEL_UP, col: 0, row: 0 }, 0)).toBe("\x1b[M" + String.fromCharCode(96, 33, 33));
    expect(encodeMouse({ kind: "press", button: 0, col: 300, row: 0 }, 0)).toBeNull();
  });
});

const runs = (...texts) => texts.map((text) => ({ fg: 0, bg: 0, style: 0, text }));

describe("findUrls", () => {
  it("finds URLs as cell ranges and trims sentence punctuation", () => {
    expect(findUrls(runs("ver https://a.dev/x.", " ok"))).toEqual([{ col: 4, end: 19, uri: "https://a.dev/x" }]);
  });

  it("keeps balanced parentheses and drops an unbalanced closer", () => {
    expect(findUrls(runs("(https://w.org/A_(b))")).map((l) => l.uri)).toEqual(["https://w.org/A_(b)"]);
  });

  it("maps columns past wide characters", () => {
    expect(findUrls(runs("日本 http://localhost:3000/"))).toEqual([{ col: 5, end: 27, uri: "http://localhost:3000/" }]);
  });

  it("ignores bare schemes and other protocols", () => {
    expect(findUrls(runs("https:// ftp://x.org"))).toEqual([]);
  });
});

describe("linkAt", () => {
  it("prefers the OSC 8 link over text under the same cell", () => {
    const osc = [{ col: 0, end: 4, uri: "https://real.dev" }];
    expect(linkAt(runs("docs https://b.dev"), osc, 2).uri).toBe("https://real.dev");
    expect(linkAt(runs("docs https://b.dev"), osc, 6).uri).toBe("https://b.dev");
    expect(linkAt(runs("docs https://b.dev"), osc, 4)).toBeNull();
  });
});

describe("linkTarget", () => {
  it("sends web links to the browser", () => {
    expect(linkTarget("https://a.dev/x")).toEqual({ kind: "web", url: "https://a.dev/x" });
  });

  it("opens file links in the editor with the decoded path", () => {
    expect(linkTarget("file:///home/u/a%20b.sh")).toEqual({ kind: "file", path: "/home/u/a b.sh" });
    expect(linkTarget("file://localhost/etc/hosts")).toEqual({ kind: "file", path: "/etc/hosts" });
  });

  it("refuses file links that name another host", () => {
    expect(linkTarget("file://otra-maquina/etc/hosts")).toBeNull();
  });

  it("refuses other schemes and malformed text", () => {
    expect(linkTarget("javascript:alert(1)")).toBeNull();
    expect(linkTarget("vscode://x")).toBeNull();
    expect(linkTarget("not a url")).toBeNull();
    expect(linkTarget("file:///")).toBeNull();
  });
});

describe("wantsRemoteImagePaste", () => {
  const ctrlV = { ctrlKey: true, shiftKey: false, altKey: false, metaKey: false, code: "KeyV" };
  const agent = { agent: "agy", state: "waiting" };

  it("takes plain Ctrl+V only for an agent on an SSH space", () => {
    expect(wantsRemoteImagePaste(ctrlV, { remote: "rbpi8gbl", agent })).toBe(true);
    expect(wantsRemoteImagePaste(ctrlV, { remote: null, agent })).toBe(false);
    expect(wantsRemoteImagePaste(ctrlV, { remote: "rbpi8gbl", agent: null })).toBe(false);
  });

  it("leaves Ctrl+Shift+V and other chords alone", () => {
    expect(wantsRemoteImagePaste({ ...ctrlV, shiftKey: true }, { remote: "h", agent })).toBe(false);
    expect(wantsRemoteImagePaste({ ...ctrlV, code: "KeyC" }, { remote: "h", agent })).toBe(false);
    expect(wantsRemoteImagePaste({ ...ctrlV, ctrlKey: false }, { remote: "h", agent })).toBe(false);
  });
});
