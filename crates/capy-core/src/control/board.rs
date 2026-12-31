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
    rate: Rate,
}

/// Counts what a board makes capy do.
#[derive(Default)]
pub struct Rate {
    second: Option<Instant>,
    in_second: usize,
}

impl Rate {
    /// One more. Whether they are too many for one second.
    pub fn is_over(&mut self, now: Instant) -> bool {
        if self.second.is_none_or(|start| now - start >= Duration::from_secs(1)) {
            (self.second, self.in_second) = (Some(now), 0);
        }
        self.in_second += 1;
        self.in_second > MAX_PER_SECOND
    }
}

impl Inbox {
    pub fn receive(&mut self, text: &str) -> Received {
        self.receive_at(text, Instant::now())
    }

    fn receive_at(&mut self, text: &str, now: Instant) -> Received {
        let is_over = self.rate.is_over(now);
        // `bridge.js` keeps the same limits before a message costs anything here, and says `flood`.
        if text == "flood" || is_over || text.len() > MAX_MESSAGE {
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

/// Looks after the boards from a thread of its own, because one of them can keep the one of the window busy.
pub struct Guard {
    own: Vec<u32>,
    known: Vec<u32>,
    shared: Vec<u32>,
    shared_mb: u64,
    capy_mb: u64,
    turns: u32,
}

/// The names of the processes: one for each page, and one that holds the blobs of all.
pub struct Names {
    pub page: &'static str,
    pub shared: &'static str,
}

/// In MB. A board that needs more ends.
pub const MAX_MEMORY: u64 = 512;
/// Looking for new processes costs more than asking for the memory of the known ones.
const LOOK_EVERY: u32 = 25;

impl Guard {
    /// Before the first board: the pages there are now are of capy.
    pub fn new(names: &Names) -> Self {
        let shared = children(names.shared);
        Guard { own: children(names.page), known: Vec::new(), shared_mb: total_mb(&shared), shared, capy_mb: memory_mb(std::process::id()), turns: 0 }
    }

    /// One look. `boards`: how many there are. `is_stuck`: capy's window does not answer. Ends one that
    /// takes too much, and all of them when what grows, or does not answer, is what they share.
    pub fn look(&mut self, names: &Names, boards: usize, is_stuck: bool) {
        self.known.retain(|pid| is_child(*pid, names.page));
        if self.turns % LOOK_EVERY == 0 || self.known.len() < boards {
            self.shared = children(names.shared);
            for pid in children(names.page) {
                if !self.own.contains(&pid) && !self.known.contains(&pid) {
                    give_up_first(pid);
                    self.known.push(pid);
                }
            }
        }
        self.turns = self.turns.wrapping_add(1);
        let (shared, capy) = (total_mb(&self.shared), memory_mb(std::process::id()));
        let is_too_much = shared > self.shared_mb + MAX_MEMORY || capy > self.capy_mb + MAX_MEMORY;
        if is_too_much {
            // What is left when they are gone is not of the next ones.
            (self.shared_mb, self.capy_mb) = (shared, capy);
        }
        self.known.iter().filter(|pid| is_stuck || is_too_much || memory_mb(**pid) > MAX_MEMORY).for_each(|pid| end_child(*pid, names.page));
    }
}

/// Tells a window that the boards keep busy, at once or in bursts, from one that only waits, such as for
/// a machine that does not answer.
pub struct Pulse {
    at: Instant,
    cpu: Duration,
    busy: Duration,
}

/// The time without a free moment, and working, that ends the boards. Free time takes away half of its length.
const MAX_BUSY: Duration = Duration::from_secs(2);

impl Pulse {
    pub fn new() -> Self {
        Pulse { at: Instant::now(), cpu: main_thread_cpu(), busy: Duration::ZERO }
    }

    /// `is_free`: the window had a free moment since the last time. Whether it is busy too often.
    pub fn is_stuck(&mut self, is_free: bool) -> bool {
        let (now, cpu) = (Instant::now(), main_thread_cpu());
        let (passed, worked) = (now - self.at, cpu.saturating_sub(self.cpu));
        (self.at, self.cpu) = (now, cpu);
        self.add(is_free, passed, worked)
    }

    fn add(&mut self, is_free: bool, passed: Duration, worked: Duration) -> bool {
        self.busy = if is_free || worked < passed / 2 { self.busy.saturating_sub(passed / 2) } else { self.busy + passed };
        let is_stuck = self.busy > MAX_BUSY;
        if is_stuck {
            // The next board starts from nothing.
            self.busy = Duration::ZERO;
        }
        is_stuck
    }
}

impl Default for Pulse {
    fn default() -> Self {
        Self::new()
    }
}

/// The time the thread of the window has used.
fn main_thread_cpu() -> Duration {
    let pid = std::process::id();
    let stat = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/stat")).unwrap_or_default();
    // After the name: state, parent, … `utime` and `stime` are the 12th and 13th.
    let ticks: u64 = stat.rsplit_once(") ").into_iter().flat_map(|(_, rest)| rest.split(' ').skip(11).take(2)).filter_map(|n| n.parse::<u64>().ok()).sum();
    // SAFETY: it only takes a number.
    let per_second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
    Duration::from_millis(ticks * 1000 / per_second)
}

fn total_mb(pids: &[u32]) -> u64 {
    pids.iter().map(|pid| memory_mb(*pid)).sum()
}

/// The processes of that name that this one started. The kernel keeps 15 characters of a name.
fn children(name: &str) -> Vec<u32> {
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
fn end_child(pid: u32, name: &str) {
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
fn give_up_first(pid: u32) {
    let _ = std::fs::write(format!("/proc/{pid}/oom_score_adj"), "1000");
}

/// Memory a process has in use now, swapped out or not. 0 when it is gone.
fn memory_mb(pid: u32) -> u64 {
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
    fn a_guard_ends_every_board_when_the_window_does_not_answer_and_nothing_of_capy() {
        // Names of its own, as other tests start processes at the same time.
        let link = std::env::temp_dir().join(format!("pg-{}", std::process::id()));
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink("/usr/bin/sleep", &link).unwrap();
        let page: &'static str = Box::leak(link.file_name().unwrap().to_str().unwrap().to_string().into_boxed_str());
        let names = Names { page, shared: "none-of-these" };
        let start = |count: usize| {
            use std::os::unix::process::CommandExt;
            let child = std::process::Command::new(&link).arg0("sleep").arg("30").spawn().unwrap();
            let is_there = (0..200).any(|_| {
                std::thread::sleep(Duration::from_millis(10));
                children(page).len() == count
            });
            assert!(is_there);
            child
        };
        let mut capy = start(1);
        let mut guard = Guard::new(&names);
        let mut first = start(2);
        guard.look(&names, 1, false);
        assert!(is_child(first.id(), page), "it does nothing wrong");
        first.kill().unwrap();
        first.wait().unwrap();
        // One that takes the place of another is looked after at once.
        let mut second = start(2);
        guard.look(&names, 1, false);
        assert_eq!(guard.known, [second.id()]);
        guard.look(&names, 1, true);
        assert!(!second.wait().unwrap().success());
        assert!(is_child(capy.id(), page), "it was there before the boards");
        capy.kill().unwrap();
        capy.wait().unwrap();
        std::fs::remove_file(link).unwrap();
    }

    #[test]
    fn a_window_is_stuck_when_it_works_without_a_pause_or_in_bursts_and_not_when_it_waits() {
        let turn = Duration::from_millis(200);
        // How many turns of each kind until it is stuck, in ten seconds: busy ones, then free ones.
        let turns = |busy: usize, free: usize, worked: Duration| {
            let mut pulse = Pulse::new();
            (1..=50).find(|n| pulse.add((n - 1) % (busy + free) >= busy, turn, worked))
        };
        assert_eq!(turns(50, 0, turn), Some(11));
        assert!(turns(5, 2, turn).is_some_and(|n| n < 25), "in bursts");
        assert_eq!(turns(50, 0, turn / 10), None, "it waits for something else");
        assert_eq!(turns(1, 2, turn), None, "a normal load");
    }

    #[test]
    fn counts_what_a_board_does_in_each_second() {
        let (mut rate, start) = (Rate::default(), Instant::now());
        assert!((0..MAX_PER_SECOND).all(|_| !rate.is_over(start)));
        assert!(rate.is_over(start));
        assert!(!rate.is_over(start + Duration::from_secs(1)));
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
