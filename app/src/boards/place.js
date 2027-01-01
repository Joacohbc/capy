// Where a board's native view goes. It is drawn over the page, so it hides while anything of capy
// that floats touches its gap.

/** Everything that floats over the panels. `place.test.js` fails when a new one is missing. */
export const LAYERS = [
  ".notices-behind", ".notices-panel",
  ".backdrop", ".menu", ".popup", ".pc-menu", ".scrim", ".token-gate", ".drag-ghost", ".drop-zone", ".md-expand", ".row.editing",
  ".mode", ".notice", ".slot.floating", ".window.compact aside", ".tiles.editing", ".tile-menu", ".tile-bar",
  // Of CodeMirror and of the notes, which can leave their panel.
  ".cm-tooltip", ".preview", ".tip", ".excalidraw-tooltip", ".Modal__background",
].join(", ");

const DRAGGING = /\bdragging\b|\bdragging-/;

const touches = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;

/** The part of the window the view takes, or null while it has to hide. */
export function rectFor(gap, root = document) {
  const box = gap.getBoundingClientRect();
  if (box.width < 1 || box.height < 1 || DRAGGING.test(root.body.className)) return null;
  for (const layer of root.querySelectorAll(LAYERS)) {
    if (!layer.contains(gap) && touches(layer.getBoundingClientRect(), box)) return null;
  }
  return { x: box.left, y: box.top, width: box.width, height: box.height };
}

const same = (a, b) => a === b || (a && b && a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height);

/** Calls `onRect` when the place of the view changes. Returns what stops it. */
export function followGap(gap, onRect) {
  let last;
  let frame = 0;
  const check = () => {
    frame = 0;
    const rect = rectFor(gap);
    if (!same(rect, last)) onRect((last = rect));
  };
  const soon = () => (frame ||= requestAnimationFrame(check));
  const resizes = new ResizeObserver(soon);
  resizes.observe(gap);
  // Layers are added and removed as elements; what only changes of place comes from the user.
  const changes = new MutationObserver(soon);
  changes.observe(document.body, { childList: true, subtree: true });
  const classes = new MutationObserver(soon);
  classes.observe(document.body, { attributes: true, attributeFilter: ["class"] });
  const events = ["pointermove", "pointerup", "keydown", "keyup", "transitionend"];
  for (const name of events) addEventListener(name, soon, { capture: true, passive: true });
  addEventListener("resize", soon);
  // Floating panels and splits can also move without any of those.
  const timer = setInterval(() => document.hidden || soon(), 500);
  check();
  return () => {
    cancelAnimationFrame(frame);
    clearInterval(timer);
    resizes.disconnect();
    changes.disconnect();
    classes.disconnect();
    for (const name of events) removeEventListener(name, soon, { capture: true });
    removeEventListener("resize", soon);
  };
}
