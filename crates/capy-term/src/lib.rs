//! Terminal emulation without IO: feed PTY bytes in, take damaged-row frames out.

mod color;
pub mod frame;
mod serialize;

use std::sync::{Arc, Mutex};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use alacritty_terminal::Term;

pub use color::{ansi, DEFAULT_BG, DEFAULT_FG, DIM_BIT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows as usize
    }
    fn screen_lines(&self) -> usize {
        self.rows as usize
    }
    fn columns(&self) -> usize {
        self.cols as usize
    }
}

/// Side effects the emulator asks the host to perform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermEvent {
    /// Bytes that must be written back to the PTY (device status reports, etc.).
    Reply(Vec<u8>),
    Title(Option<String>),
    Bell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionKind {
    Simple,
    Word,
    Line,
}

#[derive(Clone, Default)]
struct Listener {
    events: Arc<Mutex<Vec<TermEvent>>>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let mapped = match event {
            Event::PtyWrite(text) => TermEvent::Reply(text.into_bytes()),
            Event::Title(title) => TermEvent::Title(Some(title)),
            Event::ResetTitle => TermEvent::Title(None),
            Event::Bell => TermEvent::Bell,
            _ => return,
        };
        self.events.lock().unwrap_or_else(|e| e.into_inner()).push(mapped);
    }
}

pub struct Terminal {
    term: Term<Listener>,
    parser: Processor,
    listener: Listener,
    selection_changed: bool,
}

impl Terminal {
    pub fn new(size: Size, scrollback_lines: usize) -> Self {
        let listener = Listener::default();
        let config = Config { scrolling_history: scrollback_lines, ..Config::default() };
        Self { term: Term::new(config, &size, listener.clone()), parser: Processor::new(), listener, selection_changed: false }
    }

    pub fn size(&self) -> Size {
        Size { cols: self.term.columns() as u16, rows: self.term.screen_lines() as u16 }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    /// Text of the visible screen (ignoring scrollback position), one line per row.
    pub fn screen_text(&self) -> String {
        let grid = self.term.grid();
        let mut out = String::new();
        for line in 0..self.term.screen_lines() {
            let row = &grid[Line(line as i32)];
            let text: String = (0..self.term.columns()).map(|c| row[Column(c)].c).collect();
            out.push_str(text.trim_end());
            out.push('\n');
        }
        out
    }

    pub fn take_events(&mut self) -> Vec<TermEvent> {
        std::mem::take(&mut *self.listener.events.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn resize(&mut self, size: Size) {
        if size != self.size() {
            self.term.resize(size);
        }
    }

    /// Positive `lines` scrolls back into history.
    pub fn scroll(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_to_bottom(&mut self) {
        if self.term.grid().display_offset() != 0 {
            self.term.scroll_display(Scroll::Bottom);
        }
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub fn select_start(&mut self, col: u16, row: u16, kind: SelectionKind) {
        let ty = match kind {
            SelectionKind::Simple => SelectionType::Simple,
            SelectionKind::Word => SelectionType::Semantic,
            SelectionKind::Line => SelectionType::Lines,
        };
        let point = self.viewport_point(col, row);
        self.term.selection = Some(Selection::new(ty, point, Side::Left));
        self.selection_changed = true;
    }

    pub fn select_update(&mut self, col: u16, row: u16) {
        let point = self.viewport_point(col, row);
        if let Some(selection) = self.term.selection.as_mut() {
            selection.update(point, Side::Right);
            self.selection_changed = true;
        }
    }

    pub fn select_clear(&mut self) {
        if self.term.selection.take().is_some() {
            self.selection_changed = true;
        }
    }

    pub fn selection_text(&self) -> Option<String> {
        self.term.selection_to_string().filter(|s| !s.is_empty())
    }

    pub fn take_frame(&mut self, full: bool) -> Vec<u8> {
        let full = full || std::mem::take(&mut self.selection_changed);
        frame::encode(&mut self.term, full)
    }

    /// Serializes scrollback and visible rows to ANSI bytes, capped to `max_lines` and `max_bytes`.
    pub fn serialize_ansi(&self, max_lines: usize, max_bytes: usize) -> Vec<u8> {
        serialize::serialize_ansi(&self.term, max_lines, max_bytes)
    }

    fn viewport_point(&self, col: u16, row: u16) -> Point {
        let offset = self.term.grid().display_offset() as i32;
        let col = (col as usize).min(self.term.columns().saturating_sub(1));
        let row = (row as i32).min(self.term.screen_lines() as i32 - 1);
        Point::new(Line(row - offset), Column(col))
    }
}

#[cfg(test)]
mod tests;
