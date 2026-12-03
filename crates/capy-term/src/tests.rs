use crate::frame::{
    Frame, Link, MODE_ALT_SCREEN, MODE_APP_CURSOR, MODE_BRACKETED_PASTE, MODE_CURSOR_VISIBLE, MODE_MOUSE, MODE_MOUSE_DRAG,
    MODE_MOUSE_MOTION, MAX_FRAME_LINKS, MAX_FRAME_LINK_BYTES, STYLE_BOLD, STYLE_SELECTED,
};
use crate::{ansi, SelectionKind, Size, TermEvent, Terminal, DEFAULT_BG, DEFAULT_FG};

fn term(cols: u16, rows: u16) -> Terminal {
    Terminal::new(Size { cols, rows }, 100)
}

fn frame(t: &mut Terminal, full: bool) -> Frame {
    Frame::decode(&t.take_frame(full)).expect("valid frame")
}

#[test]
fn plain_text_lands_on_first_row_with_default_colors() {
    let mut t = term(20, 4);
    t.feed(b"hello");
    let f = frame(&mut t, true);
    assert_eq!((f.cols, f.rows), (20, 4));
    assert_eq!(f.line_text(0).unwrap().trim_end(), "hello");
    let run = &f.lines[0].1[0];
    assert_eq!((run.fg, run.bg), (DEFAULT_FG, DEFAULT_BG));
    assert_eq!(f.cursor, (5, 0));
    assert!(f.modes & MODE_CURSOR_VISIBLE != 0);
}

#[test]
fn sgr_colors_and_bold_split_runs() {
    let mut t = term(20, 2);
    t.feed(b"\x1b[1;31mred\x1b[0m \x1b[38;2;1;2;3mrgb");
    let f = frame(&mut t, true);
    let runs = &f.lines[0].1;
    assert_eq!(runs[0].text, "red");
    assert_eq!(runs[0].fg, ansi(1));
    assert!(runs[0].style & STYLE_BOLD != 0);
    let rgb = runs.iter().find(|r| r.text.starts_with("rgb")).unwrap();
    assert_eq!(rgb.fg, 0x010203);
}

#[test]
fn second_frame_only_carries_damaged_rows() {
    let mut t = term(10, 5);
    t.feed(b"a\r\nb\r\nc");
    frame(&mut t, true);
    t.feed(b"\x1b[1;1Hz");
    let f = frame(&mut t, false);
    let rows: Vec<u16> = f.lines.iter().map(|(i, _)| *i).collect();
    assert!(rows.contains(&0));
    assert!(!rows.contains(&1), "untouched row 1 must not be resent: {rows:?}");
}

#[test]
fn wide_chars_occupy_one_run_slot_without_spacer() {
    let mut t = term(10, 1);
    t.feed("日本x".as_bytes());
    let f = frame(&mut t, true);
    assert_eq!(f.line_text(0).unwrap().trim_end(), "日本x");
}

#[test]
fn modes_track_alt_screen_app_cursor_and_bracketed_paste() {
    let mut t = term(10, 2);
    t.feed(b"\x1b[?1049h\x1b[?1h\x1b[?2004h");
    let f = frame(&mut t, true);
    assert!(f.modes & MODE_ALT_SCREEN != 0);
    assert!(f.modes & MODE_APP_CURSOR != 0);
    assert!(f.modes & MODE_BRACKETED_PASTE != 0);
}

#[test]
fn mouse_modes_tell_click_drag_and_motion_tracking_apart() {
    let mut t = term(10, 2);
    t.feed(b"\x1b[?1000h");
    let f = frame(&mut t, true);
    assert_eq!(f.modes & (MODE_MOUSE | MODE_MOUSE_DRAG | MODE_MOUSE_MOTION), MODE_MOUSE);
    t.feed(b"\x1b[?1002h");
    assert_eq!(frame(&mut t, true).modes & (MODE_MOUSE_DRAG | MODE_MOUSE_MOTION), MODE_MOUSE_DRAG);
    t.feed(b"\x1b[?1003h");
    let f = frame(&mut t, true);
    assert!(f.modes & MODE_MOUSE != 0);
    assert_eq!(f.modes & (MODE_MOUSE_DRAG | MODE_MOUSE_MOTION), MODE_MOUSE_MOTION);
}

#[test]
fn osc8_hyperlinks_trail_the_rows_as_cell_ranges() {
    let mut t = term(30, 3);
    t.feed(b"see \x1b]8;;https://a.dev/x\x1b\\docs\x1b]8;;\x1b\\ and \x1b]8;id=1;file:///tmp/f\x1b\\f\x1b]8;;\x1b\\\r\nplain");
    let f = frame(&mut t, true);
    assert_eq!(
        f.links,
        vec![
            Link { row: 0, col: 4, end: 8, uri: "https://a.dev/x".into() },
            Link { row: 0, col: 13, end: 14, uri: "file:///tmp/f".into() },
        ]
    );
    t.feed(b"\x1b[2;1Hz");
    assert!(frame(&mut t, false).links.is_empty(), "rows without links send an empty block");
}

#[test]
fn hyperlink_spanning_wide_chars_stays_one_range() {
    let mut t = term(10, 1);
    t.feed("\x1b]8;;https://a.dev\x1b\\日本\x1b]8;;\x1b\\".as_bytes());
    let f = frame(&mut t, true);
    assert_eq!(f.links, vec![Link { row: 0, col: 0, end: 4, uri: "https://a.dev".into() }]);
}

#[test]
fn links_block_is_capped_per_frame() {
    let mut t = term(200, 10);
    let mut out = Vec::new();
    for i in 0..2000 {
        out.extend_from_slice(format!("\x1b]8;;https://a.dev/{i:0>100}\x1b\\x").as_bytes());
    }
    t.feed(&out);
    let f = frame(&mut t, true);
    assert!(f.links.len() <= MAX_FRAME_LINKS);
    assert!(f.links.iter().map(|l| l.uri.len()).sum::<usize>() <= MAX_FRAME_LINK_BYTES);
    assert!(!f.links.is_empty());
}

#[test]
fn scrollback_moves_viewport_and_hides_cursor() {
    let mut t = term(10, 3);
    for i in 0..10 {
        t.feed(format!("line{i}\r\n").as_bytes());
    }
    let f = frame(&mut t, true);
    assert_eq!(f.history, 8);
    t.scroll(2);
    let f = frame(&mut t, true);
    assert_eq!(f.display_offset, 2);
    assert_eq!(f.line_text(0).unwrap().trim_end(), "line6");
    assert_eq!(f.modes & MODE_CURSOR_VISIBLE, 0);
    t.scroll_to_bottom();
    assert_eq!(frame(&mut t, true).display_offset, 0);
}

#[test]
fn resize_reflows_dimensions() {
    let mut t = term(10, 3);
    t.resize(Size { cols: 30, rows: 8 });
    let f = frame(&mut t, true);
    assert_eq!((f.cols, f.rows, f.lines.len()), (30, 8, 8));
}

#[test]
fn selection_marks_cells_and_extracts_text() {
    let mut t = term(20, 2);
    t.feed(b"hello world");
    t.select_start(6, 0, SelectionKind::Simple);
    t.select_update(10, 0);
    assert_eq!(t.selection_text().as_deref(), Some("world"));
    let f = frame(&mut t, false);
    let selected: String = f.lines[0].1.iter().filter(|r| r.style & STYLE_SELECTED != 0).map(|r| r.text.as_str()).collect();
    assert_eq!(selected, "world");
    t.select_clear();
    assert_eq!(t.selection_text(), None);
}

#[test]
fn word_selection_expands_to_word() {
    let mut t = term(20, 1);
    t.feed(b"foo barbaz qux");
    t.select_start(6, 0, SelectionKind::Word);
    t.select_update(6, 0);
    assert_eq!(t.selection_text().as_deref(), Some("barbaz"));
}

#[test]
fn device_status_report_produces_reply_and_title_event() {
    let mut t = term(20, 2);
    t.feed(b"\x1b[6n\x1b]0;my title\x07\x07");
    let events = t.take_events();
    assert!(events.iter().any(|e| matches!(e, TermEvent::Reply(r) if r.starts_with(b"\x1b["))));
    assert!(events.contains(&TermEvent::Title(Some("my title".into()))));
    assert!(events.contains(&TermEvent::Bell));
    assert!(t.take_events().is_empty());
}

#[test]
fn serialize_ansi_round_trips_colors_scrollback_and_respects_caps() {
    let mut t = term(20, 3);
    for i in 0..6 {
        t.feed(format!("\x1b[1;31mline{i}\x1b[0m\r\n").as_bytes());
    }
    let bytes = t.serialize_ansi(100, 64 * 1024);
    let mut restored = term(20, 3);
    restored.feed(&bytes);
    let f = frame(&mut restored, true);
    assert!(f.line_text(0).unwrap().contains("line3") || restored.screen_text().contains("line5"));
    let red_run = f.lines.iter().flat_map(|(_, runs)| runs).find(|r| r.text.contains("line5")).unwrap();
    assert_eq!(red_run.fg, ansi(1));
    assert!(red_run.style & STYLE_BOLD != 0);

    // Line cap keeps only the most recent lines.
    let capped_lines = String::from_utf8(t.serialize_ansi(2, 64 * 1024)).unwrap();
    assert!(capped_lines.contains("line5"));
    assert!(!capped_lines.contains("line0"));

    // Byte cap keeps tail cleanly without panicking or producing invalid UTF-8.
    let capped_bytes = t.serialize_ansi(100, 40);
    assert!(capped_bytes.len() <= 40);
    assert!(std::str::from_utf8(&capped_bytes).is_ok());

    // Alt-screen returns empty so fullscreen TUIs are not dumped.
    t.feed(b"\x1b[?1049hfullscreen");
    assert!(t.serialize_ansi(100, 64 * 1024).is_empty());
}
