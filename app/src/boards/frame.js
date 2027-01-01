// The live part of a board in a browser (D77): a frame of capy's page without its origin. What it
// says is not trusted, and has the limits of `capy_core::control::board`.

import { boardDocument, fontFaces, FONTS_SLOT, themeCss } from "@/boards/document.js";

const MAX_LENGTH = 8 * 1024;
const MAX_PER_SECOND = 200;
const MAX_ERROR = 500;
const MAX_PATH = 4096;
const OPEN_EVERY_MS = 1000;

// Those of `is_unsafe` and `is_hidden` of `capy_core::control`, and the rest that only give format.
const HIDDEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\u034f\u115f\u1160\u17b4\u17b5\u180b-\u180f\u2060-\u206f\u2800\u3164\uffa0\ufe00-\ufe0d\ufff0-\ufffb\u{13430}-\u{1343f}\u{e0000}-\u{e0fff}]/gu;

const isTooLong = (text) => text.length > MAX_LENGTH || (text.length * 3 > MAX_LENGTH && new TextEncoder().encode(text).length > MAX_LENGTH);
const isLine = (value) => value === undefined || (Number.isInteger(value) && value > 0);

/** The longest that a browser counts a touch as of a moment ago. */
const TOUCH_LASTS_MS = 5000;

/**
 * Whether the user touched a board a moment ago. A touch anywhere in capy counts for the whole
 * page, and a board can take the keyboard by itself, so what the page saw the user do elsewhere
 * is left out: until it no longer counts, or the pointer went into the board after it.
 */
export function createTouchWatch(now = () => performance.now()) {
  let [elsewhere, entered] = [-Infinity, -Infinity];
  return {
    /** The user did something in the page; what they do in the frame does not reach it. */
    elsewhere: () => (elsewhere = now()),
    enter: () => (entered = now()),
    isTouched: (frame) => Boolean(frame) && document.activeElement === frame && Boolean(navigator.userActivation?.isActive) && (entered >= elsewhere || now() - elsewhere > TOUCH_LASTS_MS),
  };
}

/** What to do with each message of one board since it loaded. After `onFlood` it hears nothing else. */
export function createInbox({ onOpen, onError, onFlood, isTouched = () => false, now = () => performance.now() }) {
  let [since, count, openedAt, isOver] = [-Infinity, 0, -Infinity, false];
  return (data) => {
    if (isOver) return;
    const at = now();
    if (at - since >= 1000) [since, count] = [at, 0];
    isOver = ++count > MAX_PER_SECOND || (typeof data === "string" && isTooLong(data));
    if (isOver) return onFlood();
    if (typeof data !== "string") return;
    let message;
    try {
      message = JSON.parse(data);
    } catch {
      return;
    }
    if (message?.type === "error" && typeof message.text === "string") onError(message.text.slice(0, MAX_ERROR).replace(HIDDEN, " "));
    const { type, path, line, end } = message ?? {};
    if (type !== "open" || typeof path !== "string" || path.length > MAX_PATH || path.search(HIDDEN) !== -1 || !isLine(line) || !isLine(end) || at - openedAt < OPEN_EVERY_MS || !isTouched()) return;
    openedAt = at;
    onOpen({ path, line, end });
  };
}

const dataUrl = (blob) =>
  new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(new Blob([blob], { type: "font/woff2" }));
  });

async function faceCss({ family, weight, path }) {
  const answer = await fetch(path);
  return answer.ok ? `@font-face{font-family:"${family}";font-weight:${weight};src:url("${await dataUrl(await answer.blob())}")}` : "";
}

/** The board as the frame loads it: it can ask for nothing, so its fonts go inside. */
export async function framedDocument(html, { title }) {
  const faces = await Promise.all(fontFaces(html).map((face) => faceCss(face).catch(() => "")));
  return boardDocument(html, { theme: themeCss(), title, isFramed: true }).replace(FONTS_SLOT, () => `<style id="capy-fonts">${faces.join("")}</style>`);
}
