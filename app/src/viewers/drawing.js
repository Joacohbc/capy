// A finished Mermaid drawing on screen. Its text comes from the document, and its CSS can leave the
// sheet that Mermaid writes for it, so it goes in a shadow tree: it never styles the rest of capy.
import { plainLinks } from "@/viewers/markdown.js";

/**
 * Shows `svg` in `box` and returns its element, or null. `box` clips it (`contain: paint`): the
 * drawing can also style its own host, and only an element outside of both can hold it.
 */
export function showDrawing(box, svg) {
  const host = document.createElement("div");
  host.className = "mmd-drawing";
  const root = host.attachShadow({ mode: "open" });
  root.innerHTML = svg;
  plainLinks(root);
  box.style.contain = "paint";
  box.replaceChildren(host);
  const drawn = root.querySelector("svg");
  if (!drawn) return null;
  drawn.style.maxWidth = "none";
  drawn.style.display = "block";
  return drawn;
}

/** The link under an event, also inside a drawing, where `event.target` is only its host. */
export function linkOf(event) {
  return event.composedPath()[0]?.closest?.("a[href]") ?? event.target.closest?.("a[href]") ?? null;
}

/** A width that changed enough to fit a drawing again: less can be a scrollbar that comes and goes. */
export const isOtherWidth = (before, now) => now > 0 && Math.abs(now - before) > 16;

/** The colors of capy, for `mermaidConfig`. */
export function themeTokens() {
  const style = getComputedStyle(document.documentElement);
  const get = (name, fallback) => style.getPropertyValue(name).trim() || fallback;
  return {
    bg: get("--bg-card", "#18181b"),
    raised: get("--bg-raised", "#202024"),
    fg: get("--fg", "#e4e4e7"),
    muted: get("--fg-muted", "#8b8b93"),
    border: get("--border", "#ffffff17"),
    accent: get("--accent", "#7aa2f7"),
    font: get("--font-ui", "sans-serif"),
  };
}
