//! What the live part of an agent's board (D69) may do and say. Its code is not trusted.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Errors kept from one board, and the length of each, in characters.
pub const MAX_ERRORS: usize = 100;
pub const MAX_ERROR: usize = 500;
/// Capy never sends a longer one: the board that does ends.
const MAX_MESSAGE: usize = 8 * 1024;
const OPEN_EVERY: Duration = Duration::from_secs(1);
/// Each message costs time of capy's window, so a board that sends more than this in a second ends.
const MAX_PER_SECOND: usize = 200;

/// The engine applies it to everything the view loads, whatever the document says. `sandbox` stops
/// `alert` and the like, whose text would reach capy's process without any limit; a `<meta>` cannot say it.
/// `allow-same-origin` keeps the address of the board, without which its errors say nothing.
pub const CSP: &str = "sandbox allow-scripts allow-same-origin; default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' blob: data:; style-src 'unsafe-inline'; \
     img-src data: blob:; font-src data:; media-src data: blob:; worker-src blob: data:; connect-src data: blob:; form-action 'none'; base-uri 'none'";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Message {
    /// `capy-file`: the same as the `open` command, with its limits.
    Open {
        path: String,
        #[serde(default)]
        line: Option<u32>,
        #[serde(default)]
        end: Option<u32>,
    },
    Error { text: String },
}

#[derive(Debug, PartialEq)]
pub enum Received {
    Message(Message),
    Ignored,
    Flood,
}

/// The messages of one board since it loaded.
#[derive(Default)]
pub struct Inbox {
    errors: usize,
    opened: Option<Instant>,
    second: Option<Instant>,
    in_second: usize,
}

impl Inbox {
    pub fn receive(&mut self, text: &str) -> Received {
        self.receive_at(text, Instant::now())
    }

    fn receive_at(&mut self, text: &str, now: Instant) -> Received {
        if self.second.is_none_or(|start| now - start >= Duration::from_secs(1)) {
            (self.second, self.in_second) = (Some(now), 0);
        }
        self.in_second += 1;
        // `bridge.js` keeps the same limits before a message costs anything here, and says `flood`.
        if text == "flood" || self.in_second > MAX_PER_SECOND || text.len() > MAX_MESSAGE {
            return Received::Flood;
        }
        match serde_json::from_str(text) {
            Ok(Message::Error { text }) if self.errors < MAX_ERRORS => {
                self.errors += 1;
                let text = text.chars().map(|c| if super::is_unsafe(c) || super::is_hidden(c) { ' ' } else { c }).take(MAX_ERROR).collect();
                Received::Message(Message::Error { text })
            }
            Ok(Message::Open { path, .. }) if path.chars().any(|c| super::is_unsafe(c) || super::is_hidden(c)) => Received::Ignored,
            Ok(open @ Message::Open { .. }) if self.opened.is_none_or(|last| now - last >= OPEN_EVERY) => {
                self.opened = Some(now);
                Received::Message(open)
            }
            _ => Received::Ignored,
        }
    }
}

/// The processes of that name that this one started. The kernel keeps 15 characters of a name.
pub fn children(name: &str) -> Vec<u32> {
    let pids = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|entry| entry.file_name().to_str()?.parse().ok());
    pids.filter(|pid| is_child(*pid, name)).collect()
}

fn is_child(pid: u32, name: &str) -> bool {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let Some((start, rest)) = stat.rsplit_once(") ") else { return false };
    // `rest`: state, parent, …
    let is_mine = rest.split(' ').nth(1).and_then(|parent| parent.parse().ok()) == Some(std::process::id());
    is_mine && !rest.starts_with('Z') && start.split_once(" (").is_some_and(|(_, comm)| comm == &name[..name.len().min(15)])
}

/// Ends that child at once, if it still is one.
pub fn end_child(pid: u32, name: &str) {
    // SAFETY: both calls only take numbers and a null `siginfo`. The number of a process that ended can
    // pass to another one; the descriptor cannot, so what is checked is what is ended.
    unsafe {
        let fd = libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0);
        if fd < 0 {
            return;
        }
        let fd = OwnedFd::from_raw_fd(fd as i32);
        if is_child(pid, name) {
            libc::syscall(libc::SYS_pidfd_send_signal, fd.as_raw_fd(), libc::SIGKILL, std::ptr::null::<libc::siginfo_t>(), 0);
        }
    }
}

/// If the machine runs out of memory, the kernel ends this one before any other.
pub fn give_up_first(pid: u32) {
    let _ = std::fs::write(format!("/proc/{pid}/oom_score_adj"), "1000");
}

/// Memory a process has in use now, swapped out or not. 0 when it is gone.
pub fn memory_mb(pid: u32) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let sizes = status.lines().filter_map(|line| line.strip_prefix("VmRSS:").or(line.strip_prefix("VmSwap:"))?.split_whitespace().next()?.parse::<u64>().ok());
    sizes.sum::<u64>() / 1024
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        serde_json::json!({ "type": "error", "text": text }).to_string()
    }

    #[test]
    fn keeps_a_limited_number_of_short_errors() {
        let mut inbox = Inbox::default();
        assert_eq!(inbox.receive(&error(&"ñ".repeat(MAX_ERROR + 1))), Received::Message(Message::Error { text: "ñ".repeat(MAX_ERROR) }));
        assert_eq!(inbox.receive(&error("a\u{1b}[31m\nb")), Received::Message(Message::Error { text: "a [31m b".into() }));
        for _ in 2..MAX_ERRORS {
            assert!(matches!(inbox.receive(&error("x")), Received::Message(_)));
        }
        assert_eq!(inbox.receive(&error("one more")), Received::Ignored);
    }

    #[test]
    fn opens_one_file_per_second() {
        let (mut inbox, start) = (Inbox::default(), Instant::now());
        let open = r#"{"type":"open","path":"src/a.rs","line":3}"#;
        let expected = || Received::Message(Message::Open { path: "src/a.rs".into(), line: Some(3), end: None });
        assert_eq!(inbox.receive_at(open, start), expected());
        assert_eq!(inbox.receive_at(open, start + Duration::from_millis(999)), Received::Ignored);
        assert_eq!(inbox.receive_at(open, start + Duration::from_millis(1000)), expected());
    }

    #[test]
    fn ignores_what_it_does_not_know() {
        let mut inbox = Inbox::default();
        for text in ["", "{}", "[]", "null", r#"{"type":"run","path":"a"}"#, r#"{"type":"open"}"#, r#"{"type":"open","path":3}"#, r#"{"type":"open","path":"a","focus":true}"#, r#"{"type":"open","path":"a","line":-1}"#] {
            assert_eq!(inbox.receive(text), Received::Ignored, "{text}");
        }
        assert_eq!(inbox.receive(&error(&"x".repeat(MAX_MESSAGE))), Received::Flood);
    }

    #[test]
    fn ignores_a_path_with_text_the_user_would_not_see() {
        let open = |path: &str| serde_json::json!({ "type": "open", "path": path }).to_string();
        for path in ["a\u{e0041}", "a\u{200b}b", "a\nb"] {
            assert_eq!(Inbox::default().receive(&open(path)), Received::Ignored, "{path:?}");
        }
        assert!(matches!(Inbox::default().receive(&open("año/a.js")), Received::Message(_)));
    }

    #[test]
    fn knows_its_children_and_their_memory() {
        use std::os::unix::process::CommandExt;
        // A name of its own: other tests start `sleep` at the same time.
        let link = std::env::temp_dir().join(format!("kid-{}", std::process::id()));
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink("/usr/bin/sleep", &link).unwrap();
        let name = link.file_name().unwrap().to_str().unwrap();
        let mut child = std::process::Command::new(&link).arg0("sleep").arg("30").spawn().unwrap();
        // Until it runs, it has the name of this process.
        let found = (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            children(name) == [child.id()]
        });
        assert!(found);
        assert!(children(&name[..name.len() - 1]).is_empty(), "the whole name");
        assert!(children(&format!("{name}-long")).is_empty());
        assert!(memory_mb(child.id()) < 100 && memory_mb(std::process::id()) > 0);
        give_up_first(child.id());
        assert_eq!(std::fs::read_to_string(format!("/proc/{}/oom_score_adj", child.id())).unwrap().trim(), "1000");
        end_child(child.id(), "another");
        assert_eq!(children(name), [child.id()]);
        end_child(child.id(), name);
        child.wait().unwrap();
        assert_eq!((children(name), memory_mb(child.id())), (vec![], 0));
        std::fs::remove_file(&link).unwrap();
    }

    #[test]
    fn ends_a_board_that_floods_the_window() {
        assert_eq!(Inbox::default().receive("flood"), Received::Flood);
        let (mut inbox, start) = (Inbox::default(), Instant::now());
        for _ in 0..MAX_PER_SECOND {
            assert_eq!(inbox.receive_at("", start), Received::Ignored);
        }
        assert_eq!(inbox.receive_at("", start), Received::Flood);
        let mut calm = Inbox::default();
        for i in 0..MAX_PER_SECOND as u64 * 3 {
            assert_eq!(calm.receive_at("", start + Duration::from_millis(i * 10)), Received::Ignored);
        }
    }
}
