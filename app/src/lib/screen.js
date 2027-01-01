// Tells capy-web the size and visibility of this browser, so agents know where the user looks.

const INTERVAL_MS = 1000;
const MAX_SIDE = 20_000;
const MIN_SIDE = 1;
const MAX_SCALE = 10;
const MIN_SCALE = 0.1;

function rounded(value, fallback, decimals, min, max) {
  const number = Number(value);
  const usable = Number.isFinite(number) ? number : fallback;
  const factor = 10 ** decimals;
  const turned = Math.round(usable * factor) / factor;
  return Math.min(max, Math.max(min, turned));
}

function measure(where) {
  const visible = (where.document?.visibilityState ?? "visible") === "visible";
  return {
    width: rounded(where.innerWidth, MIN_SIDE, 0, MIN_SIDE, MAX_SIDE),
    height: rounded(where.innerHeight, MIN_SIDE, 0, MIN_SIDE, MAX_SIDE),
    scale: rounded(where.devicePixelRatio ?? 1, 1, 2, MIN_SCALE, MAX_SCALE),
    touch: Boolean(where.matchMedia?.("(pointer: coarse)")?.matches),
    visible,
  };
}

const same = (a, b) =>
  Boolean(a && b) &&
  a.width === b.width &&
  a.height === b.height &&
  a.scale === b.scale &&
  a.touch === b.touch &&
  a.visible === b.visible;

/** Calls `tell` with this screen now and when its size or visibility changes; returns how to stop. */
export function watchScreen(tell, where = globalThis) {
  const page = Array.from({ length: 4 }, () => Math.random().toString(36).slice(2, 10)).join("");
  const document = where.document;
  let last = null;
  let sentAt = -Infinity;
  let timer = null;

  const send = (screen) => {
    if (same(screen, last)) return;
    last = screen;
    sentAt = performance.now();
    tell({ ...screen, page });
  };

  const stop = () => {
    clearTimeout(timer);
    timer = null;
  };

  const update = () => {
    stop();
    const screen = measure(where);
    const left = INTERVAL_MS - (performance.now() - sentAt);
    // Hidden at once: the phone may stop the page before the timer.
    if ((!screen.visible && last?.visible) || left <= 0) send(screen);
    else timer = setTimeout(update, left);
  };

  send(measure(where));
  where.addEventListener?.("resize", update);
  document?.addEventListener?.("visibilitychange", update);
  return () => {
    where.removeEventListener?.("resize", update);
    document?.removeEventListener?.("visibilitychange", update);
    stop();
  };
}
