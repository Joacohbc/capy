// Reading position of viewers across remounts (tab switches destroy panels, see App.svelte `{#key tab.id}`).
// The Markdown viewer anchors to the first visible heading so the position survives content whose height
// changes after rendering (Mermaid, images); plain scroll offsets cover the virtualized and PDF viewers.

export const HEADING_SELECTOR = "h1,h2,h3,h4,h5,h6";
/** User gestures that end an automatic restore: from then on the position is the user's. */
export const USER_SCROLL_EVENTS = ["wheel", "pointerdown", "mousedown", "keydown", "touchstart"];
/** How long late content (Mermaid, images) may keep moving the restored position. */
export const RESTORE_SETTLE_MS = 4000;
/** Pause after which a new scroll re-measures the headings. */
export const TRACK_DEBOUNCE_MS = 120;

const finite = (n) => typeof n === "number" && Number.isFinite(n);
const clamp = (n, lo, hi) => Math.min(hi, Math.max(lo, n));

/** Heading identity that matches between the local and GitHub renders: normalized text + occurrence. */
export function headingKeys(texts) {
  const counts = new Map();
  return texts.map((text) => {
    const base = String(text ?? "").trim().replace(/\s+/g, " ").toLowerCase() || "#";
    const n = counts.get(base) ?? 0;
    counts.set(base, n + 1);
    return n ? `${base}#${n}` : base;
  });
}

/** Validates a stored anchor (old or foreign panel state must not break the viewer); null when unusable. */
export function normalizeAnchor(value) {
  if (!value || typeof value !== "object") return null;
  const out = {};
  if (finite(value.top)) out.top = Math.max(0, value.top);
  if (finite(value.ratio)) out.ratio = clamp(value.ratio, 0, 1);
  if (typeof value.heading === "string" && value.heading) {
    out.heading = value.heading;
    out.offset = finite(value.offset) ? value.offset : 0;
  }
  return Object.keys(out).length ? out : null;
}

/**
 * Anchor for the current scroll position. `headings` are `{ key, top }` in document order, `top` in the
 * same coordinates as `scrollTop`; the anchor is the last heading at or above the viewport's top edge.
 */
export function captureAnchor({ scrollTop, scrollHeight, clientHeight, headings = [] }) {
  const max = Math.max(0, scrollHeight - clientHeight);
  const top = Math.max(0, Math.round(scrollTop));
  const anchor = { top, ratio: max > 0 ? Math.round(Math.min(1, top / max) * 1e4) / 1e4 : 0 };
  let current = null;
  for (const h of headings) {
    if (h.top <= top + 1) current = h;
    else break;
  }
  if (current) {
    anchor.heading = current.key;
    anchor.offset = Math.round(top - current.top);
  }
  return anchor;
}

/** scrollTop that shows `anchor` again: its heading + offset, else the saved offset or ratio; clamped. */
export function resolveAnchor(anchor, { scrollHeight, clientHeight, headings = [] }) {
  const a = normalizeAnchor(anchor);
  const max = Math.max(0, scrollHeight - clientHeight);
  if (!a) return 0;
  let target;
  const heading = a.heading ? headings.find((h) => h.key === a.heading) : null;
  if (heading) target = heading.top + a.offset;
  else if (a.heading && finite(a.ratio)) target = a.ratio * max; // The heading is gone (file edited).
  else target = a.top ?? (a.ratio ?? 0) * max;
  return clamp(Math.round(target), 0, max);
}

/** Headings of `root` with their offset inside the scroll container `scrollEl`. */
export function measureHeadings(scrollEl, root) {
  if (!scrollEl || !root) return [];
  const base = scrollEl.getBoundingClientRect().top - scrollEl.scrollTop;
  const els = [...root.querySelectorAll(HEADING_SELECTOR)];
  const keys = headingKeys(els.map((el) => el.textContent));
  return els.map((el, i) => ({ key: keys[i], top: el.getBoundingClientRect().top - base }));
}

const layout = (scrollEl, root) => ({
  scrollTop: scrollEl.scrollTop,
  scrollHeight: scrollEl.scrollHeight,
  clientHeight: scrollEl.clientHeight,
  headings: measureHeadings(scrollEl, root),
});

export const readAnchor = (scrollEl, root) => captureAnchor(layout(scrollEl, root));

export function applyAnchor(scrollEl, root, anchor) {
  const top = resolveAnchor(anchor, layout(scrollEl, root));
  if (Math.abs(scrollEl.scrollTop - top) >= 1) scrollEl.scrollTop = top;
  return top;
}

/**
 * Follows the reading position while the user scrolls. Svelte removes a component's DOM before its
 * `onDestroy` runs (a detached element reports scrollTop 0), so the anchor must already be current then.
 * Headings are measured once per scroll burst (layout does not change while scrolling) and re-measured
 * after a pause of `debounceMs`, in case late content moved them.
 */
export function createAnchorTracker(scrollEl, root, initial = null, { debounceMs = TRACK_DEBOUNCE_MS } = {}) {
  let anchor = initial;
  let headings = null;
  let timer = null;
  return {
    get anchor() { return anchor; },
    update() {
      headings ??= measureHeadings(scrollEl, root);
      anchor = captureAnchor({ scrollTop: scrollEl.scrollTop, scrollHeight: scrollEl.scrollHeight, clientHeight: scrollEl.clientHeight, headings });
      clearTimeout(timer);
      timer = setTimeout(() => { timer = null; headings = null; }, debounceMs);
    },
    stop() { clearTimeout(timer); },
  };
}

/**
 * Keeps re-applying a restored position while late content changes the layout of `observe`, until the user
 * scrolls on their own or `settleMs` passes. `apply()` also re-applies by hand (e.g. after a re-render).
 */
export function createRestorer(scrollEl, apply, { observe = null, settleMs = RESTORE_SETTLE_MS } = {}) {
  let active = true;
  let observer = null;
  const stop = () => {
    if (!active) return;
    active = false;
    clearTimeout(timer);
    observer?.disconnect();
    for (const name of USER_SCROLL_EVENTS) scrollEl.removeEventListener(name, stop, true);
  };
  for (const name of USER_SCROLL_EVENTS) scrollEl.addEventListener(name, stop, true);
  if (observe && typeof ResizeObserver !== "undefined") {
    observer = new ResizeObserver(() => active && apply());
    observer.observe(observe);
  }
  const timer = setTimeout(stop, settleMs);
  return {
    get active() { return active; },
    apply() { if (active) apply(); },
    stop,
  };
}

/** PDF zoom range of the viewer's −/+ buttons; 0 means "fit width". */
export const PDF_ZOOM_MIN = 0.25;
export const PDF_ZOOM_MAX = 5;
/** Open JSON branches kept in the panel state: beyond either cap (e.g. "expand all") they are not saved. */
export const MAX_SAVED_EXPANDED = 500;
export const MAX_SAVED_EXPANDED_CHARS = 32 * 1024;

const expandedFits = (list) =>
  list.length <= MAX_SAVED_EXPANDED && list.every((p) => typeof p === "string") && list.reduce((n, p) => n + p.length, 0) <= MAX_SAVED_EXPANDED_CHARS;

/** Plain scroll state of the virtualized/PDF viewers, validated; unknown fields are dropped. */
export function normalizeScrollView(value) {
  const out = { top: 0 };
  if (!value || typeof value !== "object") return out;
  if (finite(value.top)) out.top = Math.max(0, Math.round(value.top));
  if (finite(value.page) && value.page >= 1) out.page = Math.floor(value.page);
  if (finite(value.zoom) && value.zoom > 0) out.zoom = clamp(value.zoom, PDF_ZOOM_MIN, PDF_ZOOM_MAX);
  if (Array.isArray(value.expanded) && expandedFits(value.expanded)) out.expanded = value.expanded;
  return out;
}

/** JSON branches worth saving: null when they are the default (`initial`) or exceed the caps. */
export function expandedToSave(expanded, initial) {
  const list = [...expanded];
  return expandedFits(list) && !sameView(list, [...initial]) ? list : null;
}

/** Puts a saved offset back and returns the one the browser kept (clamped when the content shrank). */
export function restoreScrollTop(el, top) {
  if (!el) return 0;
  if (top) el.scrollTop = top;
  return el.scrollTop;
}

/**
 * View to store when a viewer is destroyed, or null to write nothing: before its first load finished
 * (`ready` false) the defaults on screen must not overwrite the saved position, and unchanged views are skipped.
 */
export const viewToSave = (view, saved, ready) => (ready && !sameView(view, saved) ? view : null);

/**
 * Last scrollTop of `el`, read on every scroll: Svelte removes the DOM before `onDestroy`, when a detached
 * element reports 0, so the value must already be known by then.
 */
export function createScrollTopTracker(el, initial = 0) {
  let top = initial;
  const onScroll = () => (top = el.scrollTop);
  el.addEventListener("scroll", onScroll, { passive: true });
  return {
    get top() { return top; },
    stop() { el.removeEventListener("scroll", onScroll); },
  };
}

const canonical = (v) =>
  Array.isArray(v) ? v.map(canonical) : v && typeof v === "object" ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, canonical(v[k])])) : v;

/** True when two stored views are equal (key order aside), so a remount that did not move does not rewrite the workspace. */
export const sameView = (a, b) => JSON.stringify(canonical(a ?? null)) === JSON.stringify(canonical(b ?? null));
