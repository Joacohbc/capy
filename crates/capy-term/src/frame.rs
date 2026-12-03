//! Binary frame codec shared by `capyd` (encoder) and the UI renderer (decoder in JS).
//!
//! Little-endian layout:
//! ```text
//! header: cols u16, rows u16, cursor_col u16, cursor_row u16, modes u16,
//!         display_offset u32, history u32, row_count u16
//! row:    index u16, run_count u16
//! run:    fg u32, bg u32, style u8, len u16, utf8[len]
//! links:  link_count u16, then per link: row u16, col u16, end u16, uri_len u16, utf8[uri_len]
//! ```
//!
//! The links block trails the rows so decoders that predate it simply stop before it; it lists
//! the OSC 8 hyperlinks of the rows in this frame as half-open cell ranges `[col, end)`.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{TermDamage, TermMode};
use alacritty_terminal::vte::ansi::Color;
use alacritty_terminal::Term;

use crate::color::{dim_rgb, resolve};

pub const MODE_CURSOR_VISIBLE: u16 = 1 << 0;
pub const MODE_APP_CURSOR: u16 = 1 << 1;
pub const MODE_BRACKETED_PASTE: u16 = 1 << 2;
pub const MODE_ALT_SCREEN: u16 = 1 << 3;
pub const MODE_MOUSE: u16 = 1 << 4;
pub const MODE_SGR_MOUSE: u16 = 1 << 5;
pub const MODE_APP_KEYPAD: u16 = 1 << 6;
pub const MODE_FOCUS_EVENTS: u16 = 1 << 7;
/// Button-event tracking (1002): report motion while a button is held.
pub const MODE_MOUSE_DRAG: u16 = 1 << 8;
/// Any-event tracking (1003): report motion with or without a button held.
pub const MODE_MOUSE_MOTION: u16 = 1 << 9;

/// URIs longer than this are left out of the links block rather than truncated.
pub const MAX_LINK_URI_BYTES: usize = 2048;
/// Caps on one frame's links block, so output that gives every cell its own URI cannot bloat
/// each redraw or wrap the `u16` count; links past either cap are left out of that frame.
pub const MAX_FRAME_LINKS: usize = 512;
pub const MAX_FRAME_LINK_BYTES: usize = 64 * 1024;

pub const STYLE_BOLD: u8 = 1 << 0;
pub const STYLE_ITALIC: u8 = 1 << 1;
pub const STYLE_UNDERLINE: u8 = 1 << 2;
pub const STYLE_STRIKE: u8 = 1 << 3;
pub const STYLE_SELECTED: u8 = 1 << 4;

const HEADER_BYTES: usize = 20;

pub(crate) fn encode<T>(term: &mut Term<T>, full: bool) -> Vec<u8> {
    let cols = term.columns();
    let rows = term.screen_lines();
    let damaged: Vec<usize> = match (full, term.damage()) {
        (true, _) | (_, TermDamage::Full) => (0..rows).collect(),
        (_, TermDamage::Partial(lines)) => lines.filter(|l| l.is_damaged()).map(|l| l.line).collect(),
    };
    term.reset_damage();

    let grid = term.grid();
    let offset = grid.display_offset();
    let history = grid.total_lines() - rows;
    let cursor = grid.cursor.point;
    let cursor_row = cursor.line.0 + offset as i32;
    let cursor_in_view = cursor_row >= 0 && (cursor_row as usize) < rows;
    let selection = term.selection.as_ref().and_then(|s| s.to_range(term));

    let mut out = Vec::with_capacity(HEADER_BYTES + damaged.len() * (cols + 24));
    push_u16(&mut out, cols as u16);
    push_u16(&mut out, rows as u16);
    push_u16(&mut out, cursor.column.0 as u16);
    push_u16(&mut out, cursor_row.max(0) as u16);
    push_u16(&mut out, modes(*term.mode(), cursor_in_view));
    push_u32(&mut out, offset as u32);
    push_u32(&mut out, history as u32);
    push_u16(&mut out, damaged.len() as u16);

    let colors = term.colors();
    let mut text = String::with_capacity(cols * 4);
    let mut links = Links::default();
    for row_index in damaged {
        let line = Line(row_index as i32 - offset as i32);
        let row = &grid[line];
        push_u16(&mut out, row_index as u16);
        let run_count_at = out.len();
        push_u16(&mut out, 0);

        let mut runs: u16 = 0;
        let mut current: Option<(u32, u32, u8)> = None;
        text.clear();
        let mut open_link: Option<Link> = None;
        for col in 0..cols {
            let cell = &row[Column(col)];
            if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let width = if cell.flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
            track_link(&mut links, &mut open_link, cell.hyperlink(), row_index, col, width);
            let selected = selection.is_some_and(|s| s.contains(Point::new(line, Column(col))));
            let style = cell_style(colors, cell.fg, cell.bg, cell.flags, selected);
            if current.is_some_and(|c| c != style) {
                push_run(&mut out, current.unwrap_or(style), &text);
                runs += 1;
                text.clear();
            }
            current = Some(style);
            text.push(if cell.flags.contains(Flags::HIDDEN) { ' ' } else { cell.c });
        }
        if let Some(style) = current {
            push_run(&mut out, style, &text);
            runs += 1;
        }
        links.push(open_link);
        out[run_count_at..run_count_at + 2].copy_from_slice(&runs.to_le_bytes());
    }
    push_links(&mut out, &links.list);
    out
}

#[derive(Default)]
struct Links {
    list: Vec<Link>,
    bytes: usize,
}

impl Links {
    fn push(&mut self, link: Option<Link>) {
        let Some(link) = link else { return };
        if self.list.len() >= MAX_FRAME_LINKS || self.bytes + link.uri.len() > MAX_FRAME_LINK_BYTES {
            return;
        }
        self.bytes += link.uri.len();
        self.list.push(link);
    }
}

/// One OSC 8 hyperlink span on a row: cells `[col, end)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub row: u16,
    pub col: u16,
    pub end: u16,
    pub uri: String,
}

/// Extends the open link over a cell `width` cells wide, or closes it and opens the cell's own.
fn track_link(
    links: &mut Links,
    open: &mut Option<Link>,
    hyperlink: Option<alacritty_terminal::term::cell::Hyperlink>,
    row: usize,
    col: usize,
    width: u16,
) {
    let uri = hyperlink.as_ref().map(|h| h.uri()).filter(|u| !u.is_empty() && u.len() <= MAX_LINK_URI_BYTES);
    let end = col as u16 + width;
    if let (Some(link), Some(uri)) = (open.as_mut(), uri) {
        if link.uri == uri {
            link.end = end;
            return;
        }
    }
    links.push(open.take());
    *open = uri.map(|uri| Link { row: row as u16, col: col as u16, end, uri: uri.to_owned() });
}

fn push_links(out: &mut Vec<u8>, links: &[Link]) {
    push_u16(out, links.len() as u16);
    for link in links {
        push_u16(out, link.row);
        push_u16(out, link.col);
        push_u16(out, link.end);
        push_u16(out, link.uri.len() as u16);
        out.extend_from_slice(link.uri.as_bytes());
    }
}

fn modes(mode: TermMode, cursor_in_view: bool) -> u16 {
    let pairs = [
        (TermMode::APP_CURSOR, MODE_APP_CURSOR),
        (TermMode::BRACKETED_PASTE, MODE_BRACKETED_PASTE),
        (TermMode::ALT_SCREEN, MODE_ALT_SCREEN),
        (TermMode::SGR_MOUSE, MODE_SGR_MOUSE),
        (TermMode::APP_KEYPAD, MODE_APP_KEYPAD),
        (TermMode::FOCUS_IN_OUT, MODE_FOCUS_EVENTS),
        (TermMode::MOUSE_DRAG, MODE_MOUSE_DRAG),
        (TermMode::MOUSE_MOTION, MODE_MOUSE_MOTION),
    ];
    let mut bits = pairs.iter().filter(|(m, _)| mode.contains(*m)).fold(0, |acc, (_, b)| acc | b);
    if mode.intersects(TermMode::MOUSE_MODE) {
        bits |= MODE_MOUSE;
    }
    if cursor_in_view && mode.contains(TermMode::SHOW_CURSOR) {
        bits |= MODE_CURSOR_VISIBLE;
    }
    bits
}

fn cell_style(
    colors: &alacritty_terminal::term::color::Colors,
    fg: Color,
    bg: Color,
    flags: Flags,
    selected: bool,
) -> (u32, u32, u8) {
    let mut fg = resolve(colors, fg);
    let mut bg = resolve(colors, bg);
    if flags.contains(Flags::INVERSE) {
        std::mem::swap(&mut fg, &mut bg);
    }
    if flags.contains(Flags::DIM) {
        fg = dim_rgb(fg);
    }
    let pairs = [
        (Flags::BOLD, STYLE_BOLD),
        (Flags::ITALIC, STYLE_ITALIC),
        (Flags::ALL_UNDERLINES, STYLE_UNDERLINE),
        (Flags::STRIKEOUT, STYLE_STRIKE),
    ];
    let mut style = pairs.iter().filter(|(f, _)| flags.intersects(*f)).fold(0, |acc, (_, s)| acc | s);
    if selected {
        style |= STYLE_SELECTED;
    }
    (fg, bg, style)
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_run(out: &mut Vec<u8>, (fg, bg, style): (u32, u32, u8), text: &str) {
    push_u32(out, fg);
    push_u32(out, bg);
    out.push(style);
    push_u16(out, text.len() as u16);
    out.extend_from_slice(text.as_bytes());
}

/// Decoded frame, used by tests and diagnostics (the UI decodes in JS).
#[derive(Debug, Default)]
pub struct Frame {
    pub cols: u16,
    pub rows: u16,
    pub cursor: (u16, u16),
    pub modes: u16,
    pub display_offset: u32,
    pub history: u32,
    pub lines: Vec<(u16, Vec<Run>)>,
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub fg: u32,
    pub bg: u32,
    pub style: u8,
    pub text: String,
}

impl Frame {
    pub fn decode(bytes: &[u8]) -> Option<Frame> {
        let mut r = Reader { bytes, at: 0 };
        let mut frame = Frame {
            cols: r.u16()?,
            rows: r.u16()?,
            cursor: (r.u16()?, r.u16()?),
            modes: r.u16()?,
            display_offset: r.u32()?,
            history: r.u32()?,
            lines: Vec::new(),
            links: Vec::new(),
        };
        for _ in 0..r.u16()? {
            let index = r.u16()?;
            let runs = (0..r.u16()?)
                .map(|_| {
                    let (fg, bg, style) = (r.u32()?, r.u32()?, r.u8()?);
                    let len = r.u16()? as usize;
                    Some(Run { fg, bg, style, text: String::from_utf8(r.take(len)?.to_vec()).ok()? })
                })
                .collect::<Option<Vec<_>>>()?;
            frame.lines.push((index, runs));
        }
        if r.at < bytes.len() {
            for _ in 0..r.u16()? {
                let (row, col, end) = (r.u16()?, r.u16()?, r.u16()?);
                let len = r.u16()? as usize;
                let uri = String::from_utf8(r.take(len)?.to_vec()).ok()?;
                frame.links.push(Link { row, col, end, uri });
            }
        }
        Some(frame)
    }

    pub fn line_text(&self, index: u16) -> Option<String> {
        self.lines.iter().find(|(i, _)| *i == index).map(|(_, runs)| runs.iter().map(|r| r.text.as_str()).collect())
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let slice = self.bytes.get(self.at..self.at + n)?;
        self.at += n;
        Some(slice)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
}
