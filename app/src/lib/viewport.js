// The part of the page a phone leaves visible (capy-web). Android shrinks the page when the
// keyboard opens (`interactive-widget` in index.html); iOS only shrinks `visualViewport`.

const COMPACT_WIDTH = 700;
const PHONE_SIDE = 500;
const KEYBOARD_MIN_PX = 120;
const PINCHED = 1.01;

export const DESKTOP_VIEW = Object.freeze({ compact: false, touch: false, keyboard: false, height: null });

/**
 * Next view from the previous one and the page's measures. `tallest` remembers the height with
 * the keyboard closed for this width, which tells an open keyboard from a short screen;
 * `screenSide` is the short side of the screen, which tells a phone however it is held.
 */
export function nextView(prev, { width, height, visualHeight = null, scale = 1, coarse = false, screenSide = Infinity, editing = false }) {
  // Zoomed in with two fingers the visual viewport shrinks too: keep the layout still.
  if (scale > PINCHED && prev.height) return prev;
  const visible = Math.round(Math.min(height, visualHeight ?? height));
  const tallest = prev.width === width ? Math.max(prev.tallest, height) : height;
  return {
    width,
    tallest,
    height: visible,
    touch: coarse,
    compact: width <= COMPACT_WIDTH || (coarse && screenSide <= PHONE_SIDE),
    keyboard: coarse && editing && tallest - visible >= KEYBOARD_MIN_PX,
  };
}

const isEditing = () => {
  const el = document.activeElement;
  return !!el && (el.isContentEditable || el.matches("input, textarea"));
};

/** Height of the visible page, for whatever places itself in it (menus, lists). */
export function visibleHeight() {
  return parseFloat(document.documentElement.style.getPropertyValue("--app-h")) || window.innerHeight;
}

const TOUCH_ROW = 40;

/** Row height of the virtualized lists; their CSS uses the same value as `--list-row`. */
export function listRowHeight(pointerRow) {
  return document.documentElement.classList.contains("web-touch") ? TOUCH_ROW : pointerRow;
}

/** Scrolls the field being edited back into view once the keyboard took its place. */
function revealFocused() {
  const field = document.activeElement;
  if (!field || field === document.body || field.matches("[data-terminal-input]")) return;
  const node = field.isContentEditable ? document.getSelection()?.anchorNode : field;
  (node instanceof Element ? node : node?.parentElement)?.scrollIntoView({ block: "nearest" });
}

/** Follows the visible area, sizes the page to it and reports each change; returns a stop. */
export function watchViewport(onChange) {
  const root = document.documentElement;
  const visual = window.visualViewport;
  const coarse = window.matchMedia("(pointer: coarse)");
  let view = { ...DESKTOP_VIEW, width: 0, tallest: 0 };

  // iOS zooms into any field with small text and never zooms back; it still allows pinching.
  if (/iPhone|iPad|iPod/.test(navigator.userAgent) || (/Mac/.test(navigator.userAgent) && navigator.maxTouchPoints > 1)) {
    const meta = document.querySelector('meta[name="viewport"]');
    if (meta && !meta.content.includes("maximum-scale")) meta.content += ", maximum-scale=1.0";
  }

  function update() {
    const next = nextView(view, { width: window.innerWidth, height: window.innerHeight, visualHeight: visual?.height, scale: visual?.scale, coarse: coarse.matches, screenSide: Math.min(window.screen.width, window.screen.height), editing: isEditing() });
    if (next === view) return;
    const opened = next.keyboard && next.height !== view.height;
    view = next;
    root.classList.toggle("web-touch", view.touch);
    root.style.setProperty("--app-h", `${view.height}px`);
    // iOS scrolls the page to show the field under the keyboard; it already fits.
    if (view.touch && (window.scrollY || visual?.offsetTop)) window.scrollTo(0, 0);
    onChange(view);
    if (opened) requestAnimationFrame(revealFocused);
  }

  update();
  const sources = [[window, "resize"], [visual, "resize"], [visual, "scroll"], [coarse, "change"]].filter(([target]) => target);
  for (const [target, type] of sources) target.addEventListener(type, update);
  return () => {
    for (const [target, type] of sources) target.removeEventListener(type, update);
  };
}
