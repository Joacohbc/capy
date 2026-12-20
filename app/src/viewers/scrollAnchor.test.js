// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  applyAnchor,
  captureAnchor,
  createAnchorTracker,
  createRestorer,
  createScrollTopTracker,
  expandedToSave,
  MAX_SAVED_EXPANDED,
  MAX_SAVED_EXPANDED_CHARS,
  headingKeys,
  normalizeAnchor,
  normalizeScrollView,
  readAnchor,
  resolveAnchor,
  RESTORE_SETTLE_MS,
  restoreScrollTop,
  sameView,
  viewToSave,
} from "@/viewers/scrollAnchor.js";

const VIEW = { scrollHeight: 5000, clientHeight: 500 };
const HEADINGS = [
  { key: "intro", top: 0 },
  { key: "install", top: 800 },
  { key: "usage", top: 2000 },
];

describe("headingKeys", () => {
  it("normalizes text and numbers repeated headings", () => {
    expect(headingKeys(["  Usage ", "Install\n  now", "usage", "", "USAGE"])).toEqual(["usage", "install now", "usage#1", "#", "usage#2"]);
  });
});

describe("captureAnchor / resolveAnchor", () => {
  it("anchors to the last heading above the viewport top with the offset inside it", () => {
    expect(captureAnchor({ ...VIEW, scrollTop: 1000, headings: HEADINGS })).toEqual({ top: 1000, ratio: 0.2222, heading: "install", offset: 200 });
    expect(captureAnchor({ ...VIEW, scrollTop: 800.4, headings: HEADINGS }).heading).toBe("install");
  });

  it("round-trips to the same scrollTop with the same layout", () => {
    for (const scrollTop of [0, 1, 799, 800, 1234, 4500]) {
      const anchor = captureAnchor({ ...VIEW, scrollTop, headings: HEADINGS });
      expect(resolveAnchor(anchor, { ...VIEW, headings: HEADINGS })).toBe(scrollTop);
    }
  });

  it("follows its heading when content above it grows after rendering (Mermaid, images)", () => {
    const anchor = captureAnchor({ ...VIEW, scrollTop: 2100, headings: HEADINGS });
    const grown = HEADINGS.map((h) => (h.key === "intro" ? h : { ...h, top: h.top + 600 }));
    expect(resolveAnchor(anchor, { scrollHeight: 5600, clientHeight: 500, headings: grown })).toBe(2700);
  });

  it("falls back to the ratio when the heading disappeared and to the offset before the first heading", () => {
    const anchor = captureAnchor({ ...VIEW, scrollTop: 2250, headings: HEADINGS });
    expect(resolveAnchor(anchor, { scrollHeight: 10500, clientHeight: 500, headings: [] })).toBe(5000);
    const before = captureAnchor({ ...VIEW, scrollTop: 300, headings: [{ key: "late", top: 900 }] });
    expect(before.heading).toBeUndefined();
    expect(resolveAnchor(before, { ...VIEW, headings: [] })).toBe(300);
  });

  it("clamps to the scrollable range", () => {
    expect(resolveAnchor({ heading: "usage", offset: 9000 }, { ...VIEW, headings: HEADINGS })).toBe(4500);
    expect(resolveAnchor({ top: 4000 }, { scrollHeight: 400, clientHeight: 500 })).toBe(0);
  });

  it("ignores missing or malformed stored state (panels saved before views existed)", () => {
    for (const bad of [null, undefined, "x", 3, {}, { top: "1" }, { heading: 4 }]) {
      expect(normalizeAnchor(bad)).toBe(null);
      expect(resolveAnchor(bad, { ...VIEW, headings: HEADINGS })).toBe(0);
    }
    expect(normalizeAnchor({ heading: "a", top: -5, ratio: 3, extra: true })).toEqual({ heading: "a", offset: 0, top: 0, ratio: 1 });
  });
});

describe("normalizeScrollView / sameView", () => {
  it("keeps only valid fields, clamps the PDF zoom and caps the saved expanded set", () => {
    expect(normalizeScrollView(null)).toEqual({ top: 0 });
    expect(normalizeScrollView({ top: 12.6, page: 3.2, zoom: 1.5, junk: 1 })).toEqual({ top: 13, page: 3, zoom: 1.5 });
    expect(normalizeScrollView({ top: 1, page: 0, zoom: -1 })).toEqual({ top: 1 });
    expect(normalizeScrollView({ zoom: 0 })).toEqual({ top: 0 }); // 0 = fit width, the default.
    expect(normalizeScrollView({ zoom: 0.01 }).zoom).toBe(0.25);
    expect(normalizeScrollView({ zoom: 1e9 }).zoom).toBe(5);
    expect(normalizeScrollView({ expanded: ["$", "$.a"] })).toEqual({ top: 0, expanded: ["$", "$.a"] });
    expect(normalizeScrollView({ expanded: ["$", 4] })).toEqual({ top: 0 });
    expect(normalizeScrollView({ expanded: Array.from({ length: MAX_SAVED_EXPANDED + 1 }, (_, i) => `$.${i}`) })).toEqual({ top: 0 });
    expect(normalizeScrollView({ expanded: ["$", "x".repeat(MAX_SAVED_EXPANDED_CHARS)] })).toEqual({ top: 0 });
  });

  it("compares views regardless of key order", () => {
    expect(sameView({ top: 1, page: 2 }, { page: 2, top: 1 })).toBe(true);
    expect(sameView({ top: 1 }, { top: 2 })).toBe(false);
    expect(sameView(null, undefined)).toBe(true);
  });
});

describe("virtualized viewer seams (csv, json, pdf)", () => {
  /** A scroller whose browser clamps scrollTop to `height - 500`, like a real overflow element. */
  function scroller(height) {
    const el = document.createElement("div");
    let top = 0;
    Object.defineProperty(el, "scrollTop", { get: () => top, set: (v) => (top = Math.max(0, Math.min(v, height - 500))) });
    return el;
  }

  it("restores the offset the browser kept, not the saved one, when the content shrank", () => {
    expect(restoreScrollTop(scroller(10_000), 3000)).toBe(3000);
    expect(restoreScrollTop(scroller(1500), 3000)).toBe(1000); // Fewer rows now: no blank grid, no bad re-save.
    expect(restoreScrollTop(scroller(1500), 0)).toBe(0);
    expect(restoreScrollTop(null, 3000)).toBe(0);
  });

  it("writes nothing before the first load finished or when the view did not change", () => {
    const saved = normalizeScrollView({ top: 3000, expanded: ["$", "$.a"] });
    expect(viewToSave({ top: 0 }, saved, false)).toBe(null); // Unmounted while loading: keep the saved position.
    expect(viewToSave({ expanded: ["$", "$.a"], top: 3000 }, saved, true)).toBe(null);
    expect(viewToSave({ top: 10 }, saved, true)).toEqual({ top: 10 });
  });

  it("saves JSON branches only when they differ from the default and fit the caps", () => {
    const initial = new Set(["$"]);
    expect(expandedToSave(new Set(["$"]), initial)).toBe(null);
    expect(expandedToSave(new Set(["$", "$.a"]), initial)).toEqual(["$", "$.a"]);
    expect(expandedToSave(new Set(Array.from({ length: MAX_SAVED_EXPANDED + 1 }, (_, i) => `$.${i}`)), initial)).toBe(null);
    expect(expandedToSave(new Set(["$", "$." + "k".repeat(MAX_SAVED_EXPANDED_CHARS)]), initial)).toBe(null);
  });
});

describe("editor scroll across a remount", () => {
  it("keeps the last scrollTop although the detached DOM reads 0 in onDestroy", () => {
    // Reproduces the editor always coming back at the top: it read view.scrollDOM.scrollTop in onDestroy.
    const el = document.createElement("div");
    document.body.append(el);
    let top = 0;
    Object.defineProperty(el, "scrollTop", { get: () => (el.isConnected ? top : 0), set: (v) => (top = v) });
    const tracker = createScrollTopTracker(el, 0);
    el.scrollTop = 1800;
    el.dispatchEvent(new Event("scroll"));
    el.remove();
    expect(el.scrollTop).toBe(0);
    expect(tracker.top).toBe(1800);
    tracker.stop();
    expect(createScrollTopTracker(el, 250).top).toBe(250); // Starts from the restored value until a scroll.
  });
});

/**
 * A fake laid-out document in happy-dom (it has no layout): headings sit at `tops`, the container scrolls
 * over `height` px. Mirrors what MarkdownViewer measures through getBoundingClientRect.
 */
function fakeDocument(tops, height) {
  const scrollEl = document.createElement("div");
  const article = document.createElement("article");
  scrollEl.append(article);
  document.body.append(scrollEl);
  let scrollTop = 0;
  const layout = { tops, height };
  Object.defineProperty(scrollEl, "scrollTop", { get: () => scrollTop, set: (v) => (scrollTop = Math.max(0, Math.min(v, layout.height - 500))) });
  Object.defineProperty(scrollEl, "scrollHeight", { get: () => layout.height });
  Object.defineProperty(scrollEl, "clientHeight", { get: () => 500 });
  scrollEl.getBoundingClientRect = () => ({ top: 40 });
  tops.forEach((_, i) => {
    const h = document.createElement(i ? "h2" : "h1");
    h.textContent = `Section ${i}`;
    h.getBoundingClientRect = () => ({ top: 40 + layout.tops[i] - scrollTop });
    article.append(h);
  });
  return { scrollEl, article, layout };
}

describe("reading position across a remount (tab switch)", () => {
  afterEach(() => {
    document.body.replaceChildren();
    vi.useRealTimers();
  });

  it("restores the same section after unmount/remount even when diagrams grow late", () => {
    vi.useFakeTimers();
    // Mount, the user scrolls into "Section 2", the panel is destroyed by a tab switch.
    const first = fakeDocument([0, 900, 2400, 4000], 6000);
    first.scrollEl.scrollTop = 2550;
    const saved = readAnchor(first.scrollEl, first.article);
    expect(saved).toMatchObject({ heading: "section 2", offset: 150 });
    first.scrollEl.remove();

    // Remount: a fresh view starts at 0 (the bug) with Mermaid not rendered yet, so the doc is shorter.
    const second = fakeDocument([0, 500, 1600, 3200], 4500);
    expect(second.scrollEl.scrollTop).toBe(0);
    const restorer = createRestorer(second.scrollEl, () => applyAnchor(second.scrollEl, second.article, saved));
    restorer.apply();
    expect(second.scrollEl.scrollTop).toBe(1750);

    // Mermaid renders above: the restorer follows the heading.
    second.layout.tops = [0, 900, 2400, 4000];
    second.layout.height = 6000;
    restorer.apply();
    expect(second.scrollEl.scrollTop).toBe(2550);

    // The user scrolls on their own: later layout changes no longer move the view.
    second.scrollEl.dispatchEvent(new Event("wheel"));
    second.scrollEl.scrollTop = 100;
    second.layout.tops = [0, 1000, 2500, 4100];
    restorer.apply();
    expect(restorer.active).toBe(false);
    expect(second.scrollEl.scrollTop).toBe(100);
  });

  it("keeps the anchor current while scrolling, so it survives the DOM being removed before onDestroy", () => {
    vi.useFakeTimers();
    const doc = fakeDocument([0, 900, 2400], 4000);
    const measure = vi.spyOn(doc.article, "querySelectorAll");
    const tracker = createAnchorTracker(doc.scrollEl, doc.article, { heading: "section 0", offset: 0 });
    for (const top of [300, 950, 1000]) {
      doc.scrollEl.scrollTop = top;
      tracker.update();
    }
    expect(measure).toHaveBeenCalledTimes(1); // One measurement per scroll burst.
    doc.scrollEl.remove(); // Svelte detaches the DOM first: reading now would give scrollTop 0.
    expect(tracker.anchor).toMatchObject({ heading: "section 1", offset: 100 });
    vi.advanceTimersByTime(200);
    doc.layout.tops = [0, 1500, 3000];
    tracker.update();
    expect(measure).toHaveBeenCalledTimes(2);
    tracker.stop();
  });

  it("stops re-applying once late content had time to settle", () => {
    vi.useFakeTimers();
    const doc = fakeDocument([0, 900], 3000);
    const apply = vi.fn();
    const restorer = createRestorer(doc.scrollEl, apply);
    restorer.apply();
    vi.advanceTimersByTime(RESTORE_SETTLE_MS);
    restorer.apply();
    expect(apply).toHaveBeenCalledTimes(1);
    expect(restorer.active).toBe(false);
  });
});

describe("viewer wiring", () => {
  const dir = import.meta.dirname;
  it("App passes the saved view to every viewer and stores it back in the panel state", () => {
    const app = readFileSync(join(dir, "..", "App.svelte"), "utf8");
    const viewer = app.slice(app.indexOf("<Viewer\n"), app.indexOf("</Viewer>"));
    expect(viewer).toContain("viewState={p.state.view ?? null}");
    expect(viewer).toMatch(/onViewState=\{\(view\) => patchPanelState\(p\.id, \{ view: view \?\? undefined \}\)\}/);
  });
});
