//! Serializes a terminal's scrollback and visible screen to ANSI escape sequences so a session
//! can be visually restored after a reboot or daemon restart.

use std::fmt::Write as _;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use alacritty_terminal::Term;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Style {
    fg: Color,
    bg: Color,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
    inverse: bool,
    strikeout: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            fg: Color::Named(NamedColor::Foreground),
            bg: Color::Named(NamedColor::Background),
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            inverse: false,
            strikeout: false,
        }
    }
}

impl Style {
    fn from_cell(cell: &Cell) -> Self {
        let f = cell.flags;
        Self {
            fg: cell.fg,
            bg: cell.bg,
            bold: f.contains(Flags::BOLD),
            dim: f.contains(Flags::DIM),
            italic: f.contains(Flags::ITALIC),
            underline: f.intersects(Flags::ALL_UNDERLINES),
            inverse: f.contains(Flags::INVERSE),
            strikeout: f.contains(Flags::STRIKEOUT),
        }
    }
}

pub fn serialize_ansi<T>(term: &Term<T>, max_lines: usize, max_bytes: usize) -> Vec<u8> {
    if max_lines == 0 || max_bytes == 0 || term.mode().contains(TermMode::ALT_SCREEN) {
        return Vec::new();
    }
    let grid = term.grid();
    let cols = term.columns();
    let screen = term.screen_lines() as i32;
    let history = grid.history_size() as i32;
    let first_line = -history;
    let mut last_line = screen - 1;
    while last_line >= first_line && row_is_blank(&grid[Line(last_line)], cols) {
        last_line -= 1;
    }
    if last_line < first_line {
        return Vec::new();
    }
    let start_line = first_line.max(last_line - max_lines as i32 + 1);

    let mut lines: Vec<String> = Vec::new();
    let mut active = Style::default();
    for y in start_line..=last_line {
        let row = &grid[Line(y)];
        let wrapped = cols > 0 && row[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        let end = if wrapped { cols } else { trimmed_len(row, cols) };
        let mut buf = String::new();
        for x in 0..end {
            let cell = &row[Column(x)];
            if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let style = Style::from_cell(cell);
            if style != active {
                write_sgr(&mut buf, style);
                active = style;
            }
            buf.push(cell.c);
            if let Some(extra) = cell.zerowidth() {
                for &ch in extra {
                    buf.push(ch);
                }
            }
        }
        if active != Style::default() && !wrapped {
            buf.push_str("\x1b[0m");
            active = Style::default();
        }
        if y < last_line && !wrapped {
            buf.push_str("\r\n");
        }
        lines.push(buf);
    }
    if active != Style::default() {
        lines.push("\x1b[0m".into());
    }

    // Keep the most recent lines within `max_bytes` so we never split UTF-8 or ANSI escapes.
    let mut total = 0usize;
    let mut keep_from = lines.len();
    for (i, line) in lines.iter().enumerate().rev() {
        if total + line.len() > max_bytes {
            break;
        }
        total += line.len();
        keep_from = i;
    }
    let mut out = Vec::with_capacity(total);
    for line in &lines[keep_from..] {
        out.extend_from_slice(line.as_bytes());
    }
    out
}

fn is_blank_cell(cell: &Cell) -> bool {
    let style = Style::from_cell(cell);
    cell.c == ' '
        && cell.zerowidth().is_none()
        && style.bg == Color::Named(NamedColor::Background)
        && !style.underline
        && !style.inverse
        && !style.strikeout
}

fn trimmed_len(row: &alacritty_terminal::grid::Row<Cell>, cols: usize) -> usize {
    let mut end = cols;
    while end > 0 && is_blank_cell(&row[Column(end - 1)]) {
        end -= 1;
    }
    end
}

fn row_is_blank(row: &alacritty_terminal::grid::Row<Cell>, cols: usize) -> bool {
    trimmed_len(row, cols) == 0
}

fn write_sgr(out: &mut String, s: Style) {
    out.push_str("\x1b[0");
    if s.bold {
        out.push_str(";1");
    }
    if s.dim {
        out.push_str(";2");
    }
    if s.italic {
        out.push_str(";3");
    }
    if s.underline {
        out.push_str(";4");
    }
    if s.inverse {
        out.push_str(";7");
    }
    if s.strikeout {
        out.push_str(";9");
    }
    write_color(out, s.fg, false);
    write_color(out, s.bg, true);
    out.push('m');
}

fn write_color(out: &mut String, color: Color, bg: bool) {
    let (base, bright, ext) = if bg { (40, 100, 48) } else { (30, 90, 38) };
    match color {
        Color::Named(NamedColor::Foreground) if !bg => {}
        Color::Named(NamedColor::Background) if bg => {}
        Color::Named(n) => {
            let idx = n as u8;
            if idx < 8 {
                let _ = write!(out, ";{}", base + idx);
            } else if idx < 16 {
                let _ = write!(out, ";{}", bright + (idx - 8));
            }
        }
        Color::Indexed(i) if i < 8 => {
            let _ = write!(out, ";{}", base + i);
        }
        Color::Indexed(i) if i < 16 => {
            let _ = write!(out, ";{}", bright + (i - 8));
        }
        Color::Indexed(i) => {
            let _ = write!(out, ";{ext};5;{i}");
        }
        Color::Spec(rgb) => {
            let _ = write!(out, ";{ext};2;{};{};{}", rgb.r, rgb.g, rgb.b);
        }
    }
}
