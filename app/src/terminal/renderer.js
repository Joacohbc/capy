import {
  COLOR_ANSI, COLOR_DEFAULT_BG, COLOR_DEFAULT_FG, COLOR_DIM,
  MODE_CURSOR_VISIBLE, STYLE_BOLD, STYLE_ITALIC, STYLE_SELECTED, STYLE_STRIKE, STYLE_UNDERLINE,
  runWidth,
} from "@/terminal/frame.js";
import { linkAt } from "@/terminal/links.js";

const hex = (rgb) => "#" + rgb.toString(16).padStart(6, "0");

/** Draws decoded frames onto a canvas, keeping only the visible rows in memory. */
export class TerminalRenderer {
  constructor(canvas, palette) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d", { alpha: false });
    this.lines = [];
    this.links = [];
    this.hover = null;
    this.cols = 0;
    this.rows = 0;
    this.modes = 0;
    this.cursor = { col: 0, row: 0 };
    this.focused = false;
    this.setPalette(palette);
  }

  setPalette(palette) {
    this.palette = palette;
    this.font = (style) =>
      `${style & STYLE_ITALIC ? "italic " : ""}${style & STYLE_BOLD ? "bold " : ""}${palette.fontSize}px ${palette.fontFamily}`;
    this.ctx.font = this.font(0);
    this.ctx.textBaseline = "alphabetic";
    const m = this.ctx.measureText("M");
    this.cellWidth = m.width;
    // Center the font's real ascent+descent in the cell (Nerd/Monaspace fonts are taller than
    // their em box), and never make the cell shorter than the glyphs.
    const ascent = m.fontBoundingBoxAscent || palette.fontSize * 0.8;
    const descent = m.fontBoundingBoxDescent || palette.fontSize * 0.2;
    this.cellHeight = Math.max(Math.ceil(palette.fontSize * palette.lineHeight), Math.ceil(ascent + descent));
    this.baseline = Math.round((this.cellHeight - ascent - descent) / 2 + ascent);
    this.cols = 0;
  }

  gridFor(width, height) {
    return {
      cols: Math.max(2, Math.floor(width / this.cellWidth)),
      rows: Math.max(2, Math.floor(height / this.cellHeight)),
    };
  }

  cellAt(x, y) {
    return {
      col: Math.max(0, Math.min(this.cols - 1, Math.floor(x / this.cellWidth))),
      row: Math.max(0, Math.min(this.rows - 1, Math.floor(y / this.cellHeight))),
    };
  }

  color(value, fallback) {
    const base = value & ~COLOR_DIM;
    if (base === COLOR_DEFAULT_FG) return this.palette.fg;
    if (base === COLOR_DEFAULT_BG) return this.palette.bg;
    if ((base & 0x0f000000) === COLOR_ANSI) return this.palette.ansi[base & 0xff] || fallback;
    return hex(base);
  }

  resize(cols, rows) {
    if (cols === this.cols && rows === this.rows) return false;
    const dpr = window.devicePixelRatio || 1;
    this.cols = cols;
    this.rows = rows;
    this.lines = new Array(rows).fill(null);
    this.links = new Array(rows).fill(null);
    this.hover = null;
    this.canvas.width = Math.ceil(cols * this.cellWidth * dpr);
    this.canvas.height = rows * this.cellHeight * dpr;
    this.canvas.style.width = `${cols * this.cellWidth}px`;
    this.canvas.style.height = `${rows * this.cellHeight}px`;
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.ctx.textBaseline = "alphabetic";
    return true;
  }

  apply(frame) {
    const previousCursorRow = this.cursor.row;
    const resized = this.resize(frame.cols, frame.rows);
    this.modes = frame.modes;
    this.cursor = frame.cursor;
    for (const { index, runs } of frame.lines) {
      if (index >= this.rows) continue;
      this.lines[index] = runs;
      this.links[index] = frame.links?.filter((l) => l.row === index) ?? null;
      if (this.hover?.row === index) this.hover = null;
    }
    const dirty = resized ? this.lines.map((_, i) => i) : frame.lines.map((l) => l.index);
    if (previousCursorRow !== this.cursor.row && previousCursorRow < this.rows) dirty.push(previousCursorRow);
    for (const row of new Set(dirty)) this.drawLine(row);
    this.drawCursor();
  }

  /** The link (OSC 8 or plain-text URL) under a cell, as `{ col, end, uri }`, or null. */
  linkAt(row, col) {
    if (row >= this.rows) return null;
    return linkAt(this.lines[row], this.links[row], col);
  }

  /** Underlines `link` on `row` as the hovered link; null clears it. */
  setHover(row, link) {
    const next = link ? { row, col: link.col, end: link.end } : null;
    const prev = this.hover;
    if (prev?.row === next?.row && prev?.col === next?.col && prev?.end === next?.end) return;
    this.hover = next;
    for (const r of new Set([prev?.row, next?.row])) {
      if (r === undefined) continue;
      this.drawLine(r);
      if (r === this.cursor.row) this.drawCursor();
    }
  }

  redraw() {
    for (let row = 0; row < this.rows; row++) this.drawLine(row);
    this.drawCursor();
  }

  setFocused(focused) {
    this.focused = focused;
    if (this.cursor.row < this.rows) {
      this.drawLine(this.cursor.row);
      this.drawCursor();
    }
  }

  drawLine(row) {
    if (row >= this.rows) return;
    const ctx = this.ctx;
    const y = row * this.cellHeight;
    const width = this.cols * this.cellWidth;
    ctx.fillStyle = this.palette.bg;
    ctx.fillRect(0, y, width, this.cellHeight);
    const runs = this.lines[row];
    if (!runs) return;
    // Glyphs that overflow their row would be left behind when only this row is redrawn later
    // (ghost text remnants) or cut when the neighbour redraws, so each row paints only itself.
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, y, width, this.cellHeight);
    ctx.clip();

    let col = 0;
    for (const run of runs) {
      const cells = runWidth(run.text);
      const x = col * this.cellWidth;
      const w = cells * this.cellWidth;
      const bg = run.style & STYLE_SELECTED ? this.palette.selection : this.color(run.bg, this.palette.bg);
      if (bg !== this.palette.bg) {
        ctx.fillStyle = bg;
        ctx.fillRect(x, y, w, this.cellHeight);
      }
      const fg = this.color(run.fg, this.palette.fg);
      if (run.text.trim()) {
        ctx.font = this.font(run.style);
        ctx.fillStyle = fg;
        ctx.globalAlpha = run.fg & COLOR_DIM ? 0.6 : 1;
        ctx.fillText(run.text, x, y + this.baseline);
        ctx.globalAlpha = 1;
      }
      if (run.style & STYLE_UNDERLINE) {
        ctx.fillStyle = fg;
        ctx.fillRect(x, y + this.cellHeight - 2, w, 1);
      }
      if (run.style & STYLE_STRIKE) {
        ctx.fillStyle = fg;
        ctx.fillRect(x, y + Math.round(this.cellHeight / 2), w, 1);
      }
      col += cells;
    }
    if (this.hover?.row === row) {
      ctx.fillStyle = this.palette.fg;
      ctx.fillRect(this.hover.col * this.cellWidth, y + this.cellHeight - 2, (this.hover.end - this.hover.col) * this.cellWidth, 1);
    }
    ctx.restore();
  }

  drawCursor() {
    if (!(this.modes & MODE_CURSOR_VISIBLE) || this.cursor.row >= this.rows) return;
    const x = this.cursor.col * this.cellWidth;
    const y = this.cursor.row * this.cellHeight;
    const ctx = this.ctx;
    ctx.fillStyle = this.palette.cursor;
    if (!this.focused) {
      ctx.strokeStyle = this.palette.cursor;
      ctx.strokeRect(x + 0.5, y + 0.5, this.cellWidth - 1, this.cellHeight - 1);
      return;
    }
    ctx.globalAlpha = 0.85;
    ctx.fillRect(x, y, this.cellWidth, this.cellHeight);
    ctx.globalAlpha = 1;
    const ch = this.charAt(this.cursor.row, this.cursor.col);
    if (ch && ch.trim()) {
      ctx.font = this.font(0);
      ctx.fillStyle = this.palette.bg;
      ctx.fillText(ch, x, y + this.baseline);
    }
  }

  charAt(row, col) {
    let at = 0;
    for (const run of this.lines[row] ?? []) {
      for (const ch of run.text) {
        if (at === col) return ch;
        at += runWidth(ch);
        if (at > col) return null;
      }
    }
    return null;
  }

  text() {
    return this.lines.map((runs) => (runs ?? []).map((r) => r.text).join("")).join("\n");
  }
}
