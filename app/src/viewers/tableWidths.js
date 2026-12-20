// Pure width math for resizable table columns, shared by Markdown tables and note tables.

export const MIN_COL_WIDTH = 48;
export const MIN_COLUMN_WIDTH = MIN_COL_WIDTH;
export const MAX_COL_WIDTH = 4000;
export const COLUMN_STEP = 16;
export const COLUMN_STEP_LARGE = 64;

export const isColumnWidth = (value) => typeof value === "number" && Number.isFinite(value) && value > 0;

export function clampColumnWidth(width) {
  if (!Number.isFinite(width)) return MIN_COL_WIDTH;
  return Math.max(MIN_COL_WIDTH, Math.round(width));
}

/** Clamps each entry to a valid px width or null (automatic), optionally to `count` entries. */
export function normalizeColumnWidths(widths, count = null) {
  if (!Array.isArray(widths)) return [];
  const length = count == null ? widths.length : Math.max(0, Math.floor(count));
  return Array.from({ length }, (_, i) => (isColumnWidth(widths[i]) ? clampColumnWidth(widths[i]) : null));
}

export function hasFixedWidths(widths) {
  return Array.isArray(widths) && widths.some(isColumnWidth);
}

export function totalWidth(widths) {
  if (!Array.isArray(widths)) return 0;
  return widths.reduce((sum, width) => sum + (isColumnWidth(width) ? Math.round(width) : 0), 0);
}

/** New width after dragging a column border `deltaX` pixels from `startWidth`. */
export function dragDelta(startWidth, deltaX) {
  const base = isColumnWidth(startWidth) ? startWidth : MIN_COL_WIDTH;
  const delta = Number.isFinite(deltaX) ? deltaX : 0;
  return Math.max(MIN_COL_WIDTH, Math.round(base + delta));
}

/** Fills automatic columns with their measured widths so a fixed layout starts from the current sizes. */
export function materializeColumnWidths(widths, measured = []) {
  const list = Array.isArray(widths) ? widths : [];
  const sizes = Array.isArray(measured) ? measured : [];
  const count = Math.max(list.length, sizes.length);
  return Array.from({ length: count }, (_, i) => {
    if (isColumnWidth(list[i])) return clampColumnWidth(list[i]);
    if (isColumnWidth(sizes[i])) return clampColumnWidth(sizes[i]);
    return MIN_COL_WIDTH;
  });
}

/** Resizes one column by `deltaX` without going under the minimum width. */
export function resizeColumn(widths, index, deltaX) {
  const out = Array.isArray(widths) ? widths.map((width) => (isColumnWidth(width) ? clampColumnWidth(width) : MIN_COL_WIDTH)) : [];
  const col = Math.trunc(Number(index));
  if (!Number.isFinite(col) || col < 0 || col >= out.length) return out;
  out[col] = dragDelta(out[col], deltaX);
  return out;
}

export function stepColumnWidth(widths, index, delta = COLUMN_STEP) {
  return resizeColumn(widths, index, delta);
}

/** Scales measured columns proportionally to fit `available` px, never under `min` per column. */
export function scaleWidthsToFit(widths, available, min = MIN_COL_WIDTH) {
  if (!Array.isArray(widths) || !widths.length) return [];
  const floor = Number.isFinite(min) && min > 0 ? Math.round(min) : MIN_COL_WIDTH;
  const base = widths.map((width) => (isColumnWidth(width) ? Math.max(floor, Math.round(width)) : floor));
  const total = base.reduce((sum, width) => sum + width, 0);
  if (!Number.isFinite(available) || available <= 0 || total <= available) return base;
  if (available <= floor * base.length) return base.map(() => floor);
  const out = base.map(() => floor);
  let remaining = base.map((_, index) => index);
  let budget = available;
  while (remaining.length) {
    const remainingBase = remaining.reduce((sum, index) => sum + base[index], 0);
    const scale = budget / remainingBase;
    const tooSmall = remaining.filter((index) => base[index] * scale <= floor);
    if (!tooSmall.length) {
      for (const index of remaining) out[index] = Math.max(floor, Math.round(base[index] * scale));
      break;
    }
    for (const index of tooSmall) {
      out[index] = floor;
      budget -= floor;
    }
    remaining = remaining.filter((index) => !tooSmall.includes(index));
  }
  const rounded = out.map((width) => Math.max(floor, Math.round(width)));
  const cap = Math.floor(available);
  let sum = rounded.reduce((acc, width) => acc + width, 0);
  let cursor = 0;
  while (sum > cap && cursor < rounded.length * 2) {
    if (rounded[cursor] > floor) {
      rounded[cursor] -= 1;
      sum -= 1;
    }
    cursor = (cursor + 1) % rounded.length;
  }
  return rounded;
}

/** Fitted truncate widths: keep headers readable and take missing space from the widest columns first. */
export function fitTruncateWidths(contentWidths, headerWidths, available, min = MIN_COL_WIDTH, headerCap = 160) {
  if (!Array.isArray(contentWidths) || !contentWidths.length) return [];
  const floor = Number.isFinite(min) && min > 0 ? Math.round(min) : MIN_COL_WIDTH;
  const cap = Number.isFinite(headerCap) && headerCap > 0 ? Math.round(headerCap) : 160;
  const headers = Array.isArray(headerWidths) ? headerWidths : [];
  const headerFloors = contentWidths.map((_, index) => {
    const raw = isColumnWidth(headers[index]) ? Math.round(headers[index]) : floor;
    return Math.max(floor, Math.min(cap, raw));
  });
  const targets = contentWidths.map((width, index) => {
    const content = isColumnWidth(width) ? Math.max(floor, Math.round(width)) : floor;
    return Math.max(content, headerFloors[index]);
  });
  const total = targets.reduce((sum, width) => sum + width, 0);
  if (!Number.isFinite(available) || available <= 0 || total <= available) return targets;
  const headerTotal = headerFloors.reduce((sum, width) => sum + width, 0);
  const lowers = available >= headerTotal ? headerFloors : targets.map(() => floor);
  if (available <= floor * targets.length) return targets.map(() => floor);
  const out = targets.slice();
  let sum = total;
  let cursor = 0;
  while (sum > available) {
    let max = -Infinity;
    for (let i = 0; i < out.length; i++) if (out[i] > lowers[i] && out[i] > max) max = out[i];
    if (!Number.isFinite(max)) break;
    let picked = -1;
    for (let k = 0; k < out.length; k++) {
      const index = (cursor + k) % out.length;
      if (out[index] === max && out[index] > lowers[index]) { picked = index; break; }
    }
    if (picked < 0) break;
    out[picked] -= 1;
    sum -= 1;
    cursor = (picked + 1) % out.length;
  }
  return out;
}

/** Resets one column to automatic (null) while keeping the rest of the widths. */
export function resetColumn(widths, index) {
  if (!Array.isArray(widths)) return [];
  const out = widths.map((width) => (isColumnWidth(width) ? clampColumnWidth(width) : null));
  const col = Math.trunc(Number(index));
  if (!Number.isFinite(col) || col < 0) return out;
  while (out.length <= col) out.push(null);
  out[col] = null;
  return out;
}
