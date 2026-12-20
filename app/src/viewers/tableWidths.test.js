import { describe, expect, it } from "vitest";
import {
  COLUMN_STEP,
  MIN_COL_WIDTH,
  clampColumnWidth,
  dragDelta,
  fitTruncateWidths,
  hasFixedWidths,
  materializeColumnWidths,
  normalizeColumnWidths,
  resetColumn,
  resizeColumn,
  scaleWidthsToFit,
  stepColumnWidth,
  totalWidth,
} from "@/viewers/tableWidths.js";

describe("tableWidths", () => {
  it("clamps widths to the minimum column width", () => {
    expect(MIN_COL_WIDTH).toBeGreaterThan(0);
    expect(clampColumnWidth(10)).toBe(MIN_COL_WIDTH);
    expect(clampColumnWidth(120.4)).toBe(120);
    expect(clampColumnWidth(NaN)).toBe(MIN_COL_WIDTH);
  });

  it("normalizes arrays to px numbers or null (automatic)", () => {
    expect(normalizeColumnWidths([120, null, "x", 0, 200.6])).toEqual([120, null, null, null, 201]);
    expect(normalizeColumnWidths([120, null], 4)).toEqual([120, null, null, null]);
    expect(normalizeColumnWidths(null)).toEqual([]);
    expect(hasFixedWidths([null, null])).toBe(false);
    expect(hasFixedWidths([null, 120])).toBe(true);
  });

  it("sums total width and materializes measured automatic columns", () => {
    expect(totalWidth([100, 150.4, null])).toBe(250);
    expect(totalWidth(null)).toBe(0);
    expect(materializeColumnWidths([120, null], [80, 90, 70])).toEqual([120, 90, 70]);
    expect(materializeColumnWidths([], [])).toEqual([]);
  });

  it("computes drag deltas and resizes one column without going under the minimum", () => {
    expect(dragDelta(120, 30)).toBe(150);
    expect(dragDelta(120, -500)).toBe(MIN_COL_WIDTH);
    expect(COLUMN_STEP).toBe(16);
    expect(resizeColumn([100, 120], 1, -20)).toEqual([100, 100]);
    expect(resizeColumn([100, 120], 1, -500)).toEqual([100, MIN_COL_WIDTH]);
    expect(resizeColumn([100, 120], 9, 20)).toEqual([100, 120]);
    expect(stepColumnWidth([100, 120], 0, 16)).toEqual([116, 120]);
  });

  it("scales measured columns to fit the container without going under the minimum", () => {
    expect(scaleWidthsToFit([100, 300], 400)).toEqual([100, 300]);
    expect(scaleWidthsToFit([200, 600], 400)).toEqual([100, 300]);
    expect(scaleWidthsToFit([100, 500, 400], 250, 48)).toEqual([48, 112, 90]);
    expect(scaleWidthsToFit([100, 100], 60, 48)).toEqual([48, 48]);
    expect(scaleWidthsToFit([10, 100], 120, 48)).toEqual([48, 72]);
    expect(scaleWidthsToFit([100, 100, 100], 149)).toEqual([49, 50, 50]);
    expect(scaleWidthsToFit([100, 200], 0)).toEqual([100, 200]);
    expect(scaleWidthsToFit([], 400)).toEqual([]);
  });

  it("fits truncated columns keeping header floors and shrinking the widest first", () => {
    // Header «Nombre» keeps its natural 60px while the long column gives up space.
    expect(fitTruncateWidths([30, 500], [60, 100], 300)).toEqual([60, 240]);
    // A column never exceeds its content's natural width.
    expect(fitTruncateWidths([100, 150], [70, 60], 400)).toEqual([100, 150]);
    // Widest columns lose space first instead of shrinking every column proportionally.
    expect(fitTruncateWidths([100, 300], [60, 60], 250)).toEqual([100, 150]);
    // Header floor is capped at 160px.
    expect(fitTruncateWidths([300, 500], [300, 50], 250)).toEqual([160, 90]);
    // Never below MIN_COL_WIDTH even when the container is tiny.
    expect(fitTruncateWidths([100, 100], [60, 60], 40)).toEqual([MIN_COL_WIDTH, MIN_COL_WIDTH]);
    expect(fitTruncateWidths([], [], 200)).toEqual([]);
  });

  it("resets one column to automatic while keeping the rest", () => {
    expect(resetColumn([120, 200], 0)).toEqual([null, 200]);
    expect(resetColumn([120, 200], 1)).toEqual([120, null]);
    expect(resetColumn([120], 2)).toEqual([120, null, null]);
    expect(resetColumn(null, 0)).toEqual([]);
  });
});
