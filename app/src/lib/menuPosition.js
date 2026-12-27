// Pure viewport positioning for floating context menus.
// Opens downward by default, flips upward when it would clip the bottom edge,
// and clamps inside the viewport with a small margin.

import { visibleHeight } from "@/lib/viewport.js";

export const MENU_MARGIN_PX = 8;

export function placeContextMenu(anchor, size, viewport, margin = MENU_MARGIN_PX) {
  const maxX = Math.max(margin, viewport.width - size.width - margin);
  const left = Math.max(margin, Math.min(anchor.x, maxX));

  let top;
  if (anchor.y + size.height + margin <= viewport.height) {
    top = Math.max(margin, anchor.y);
  } else if (anchor.y - size.height >= margin) {
    top = anchor.y - size.height;
  } else {
    top = Math.max(margin, viewport.height - size.height - margin);
  }

  return { left, top };
}

/** Svelte action that keeps a fixed context menu inside the viewport. */
export function fitMenu(node, anchor) {
  let current = anchor;
  function apply(pos) {
    current = pos;
    if (!pos) return;
    node.style.left = "0px";
    node.style.top = "0px";
    const rect = node.getBoundingClientRect();
    const { left, top } = placeContextMenu(
      pos,
      { width: rect.width, height: rect.height },
      { width: window.innerWidth, height: visibleHeight() },
    );
    node.style.left = `${left}px`;
    node.style.top = `${top}px`;
  }
  const onResize = () => apply(current);
  window.addEventListener("resize", onResize);
  apply(anchor);
  return {
    update: apply,
    destroy: () => window.removeEventListener("resize", onResize),
  };
}
