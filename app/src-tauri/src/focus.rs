//! `ui.sock`: the first capy window listens on it, next to capyd's socket, for these requests,
//! each one line from a process of the same user (`SO_PEERCRED`):
//! - `focus` (`capy --focus`): raise the window instead of opening another one (for a desktop
//!   shortcut); `--focus` opens a new window when nothing answers. A plain `capy` always opens one.
//! - `pet <json>` (`capy pet …`, `capy_core::petctl`): a command for the pets. The window gets it as
//!   the `pet-control` event and answers through `pet_control_reply`.
//! - `ctl <json>` (`capy ui …` and `capy mcp`): see `control.rs`.

use capy_core::control::{receive_start, Reply, MAX_REQUEST};
use capy_core::petctl::{self, PetReply, PetRequest};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, State};

/// How long a pet command waits for the window to answer.
const PET_REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// Requests of one kind the window takes per second.
const RATE: usize = 20;
/// A `focus` or `pet` line longer than this is refused (a `say` is at most 140 characters).
const MAX_LINE: usize = 4096;

/// The bytes that tell the kind of a request. Its files come with them.
pub const START: usize = 4;

/// Requests from `ui.sock` waiting for the window's answer, by id, and when the last ones arrived.
pub struct Replies<R> {
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, Sender<R>>>,
    recent: Mutex<petctl::RateWindow>,
}

impl<R> Default for Replies<R> {
    fn default() -> Self {
        let recent = Mutex::new(petctl::RateWindow::new(RATE, Duration::from_secs(1)));
        Self { next: AtomicU64::default(), waiting: Mutex::default(), recent }
    }
}

#[derive(Clone, serde::Serialize)]
struct Asked<T> {
    id: u64,
    request: T,
}

/// The window got the request but did not answer in time: it may still act on it.
pub const NO_ANSWER: &str = "capy did not answer";

impl<R> Replies<R> {
    /// Sends `request` to the window as `event` and waits for its [`Self::answer`].
    pub fn ask<T: Clone + serde::Serialize>(&self, app: &tauri::AppHandle, event: &str, request: T, timeout: Duration) -> Result<R, &'static str> {
        self.admit()?;
        self.send(app, event, request, timeout)
    }

    /// Counts one more request, unless there were too many in the last second.
    pub fn admit(&self) -> Result<(), &'static str> {
        let is_allowed = self.recent.lock().unwrap_or_else(|e| e.into_inner()).allow(Instant::now());
        if is_allowed { Ok(()) } else { Err("too many commands; try again in a second") }
    }

    /// [`Self::admit`] for a request that must not be lost: waits for its turn up to `limit`.
    pub fn admit_within(&self, limit: Duration) -> Result<(), &'static str> {
        let end = Instant::now() + limit;
        loop {
            match self.admit() {
                Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
                admitted => return admitted,
            }
        }
    }

    /// [`Self::ask`] for a request already counted by [`Self::admit`].
    pub fn send<T: Clone + serde::Serialize>(&self, app: &tauri::AppHandle, event: &str, request: T, timeout: Duration) -> Result<R, &'static str> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.waiting().insert(id, tx);
        let sent = app.emit(event, Asked { id, request });
        let reply = match sent {
            Ok(()) => rx.recv_timeout(timeout).map_err(|_| NO_ANSWER),
            Err(_) => Err("capy could not reach its window"),
        };
        self.waiting().remove(&id);
        reply
    }

    pub fn answer(&self, id: u64, reply: R) {
        if let Some(tx) = self.waiting().remove(&id) {
            let _ = tx.send(reply);
        }
    }

    fn waiting(&self) -> MutexGuard<'_, HashMap<u64, Sender<R>>> {
        self.waiting.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The window's answer to a `pet-control` event.
#[tauri::command]
pub fn pet_control_reply(replies: State<Arc<Replies<PetReply>>>, id: u64, reply: PetReply) {
    replies.answer(id, reply);
}

fn refused(message: &str) -> PetReply {
    PetReply { ok: false, message: message.into(), pets: Vec::new() }
}

/// Connects to `ui.sock` only if a process of this same user serves it: another local user who
/// planted the folder (no `XDG_RUNTIME_DIR`, so it is under /tmp) must not get our requests.
pub fn connect_own() -> Option<UnixStream> {
    let stream = UnixStream::connect(socket()).ok()?;
    crate::askpass::same_user(&stream).then_some(stream)
}

/// Hands a pet command to the window and waits for its answer.
fn ask_window(app: &tauri::AppHandle, request: PetRequest) -> PetReply {
    app.state::<Arc<Replies<PetReply>>>().ask(app, "pet-control", request, PET_REPLY_TIMEOUT).unwrap_or_else(refused)
}

/// `capy pet …`: sends one command to the running window and prints its answer. Returns the exit code.
pub fn pet_cli(args: &[String]) -> i32 {
    let session = std::env::var("CAPY_SESSION_ID").ok();
    let request = match petctl::parse_pet_args(args, session.as_deref()) {
        Ok(request) => request,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let Some(mut stream) = connect_own() else {
        eprintln!("capy is not running");
        return 1;
    };
    let _ = stream.set_read_timeout(Some(PET_REPLY_TIMEOUT + Duration::from_secs(2)));
    if stream.write_all(petctl::request_line(&request).as_bytes()).is_err() {
        eprintln!("capy is not running");
        return 1;
    }
    let mut line = String::new();
    let _ = BufReader::new(stream).take(64 * 1024).read_line(&mut line);
    let Ok(reply) = serde_json::from_str::<PetReply>(&line) else {
        eprintln!("capy did not answer");
        return 1;
    };
    let text = petctl::format_reply(&reply);
    if reply.ok {
        if !text.is_empty() {
            println!("{text}");
        }
        0
    } else {
        eprintln!("{text}");
        1
    }
}

fn socket() -> PathBuf {
    capy_proto::default_socket_path().with_file_name("ui.sock")
}

/// Asks a running capy to raise its window; true when one answered.
pub fn focus_running() -> bool {
    let Some(mut stream) = connect_own() else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    if stream.write_all(b"focus\n").is_err() {
        return false;
    }
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).is_ok() && reply.trim() == "ok"
}

fn raise(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    let _ = window.unminimize();
    let _ = window.show();
    // Window managers with focus-stealing prevention (Cinnamon, GNOME, KDE) ignore a focus
    // request from an app in the background, and a refused one makes later requests fail too,
    // so on X11 ask the window manager directly, as wmctrl does; elsewhere use the plain request.
    match activate_window() {
        Ok(true) => {}
        Ok(false) => drop(window.set_focus()),
        Err(e) => {
            eprintln!("capy: --focus: {e}");
            let _ = window.set_focus();
        }
    }
}

/// Sends `_NET_ACTIVE_WINDOW` for this process's windows. False when there is no X11 display
/// (Wayland) or no window of ours was found.
fn activate_window() -> Result<bool, Box<dyn std::error::Error>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask};

    if std::env::var_os("DISPLAY").is_none() {
        return Ok(false);
    }
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let atom = |name: &[u8]| conn.intern_atom(false, name).map(|c| c.reply().map(|r| r.atom));
    let (client_list, wm_pid, active) = (atom(b"_NET_CLIENT_LIST")??, atom(b"_NET_WM_PID")??, atom(b"_NET_ACTIVE_WINDOW")??);
    let clients = conn.get_property(false, root, client_list, AtomEnum::WINDOW, 0, u32::MAX)?.reply()?;
    let pid = std::process::id();
    let mut sent = false;
    for window in clients.value32().into_iter().flatten() {
        let owner = conn.get_property(false, window, wm_pid, AtomEnum::CARDINAL, 0, 1)?.reply()?;
        if owner.value32().and_then(|mut v| v.next()) != Some(pid) {
            continue;
        }
        // All-zero data, like wmctrl: Muffin and others honor it where they refuse an app's own.
        let event = ClientMessageEvent::new(32, window, active, [0, 0, 0, 0, 0]);
        conn.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event)?;
        sent = true;
    }
    conn.flush()?;
    Ok(sent)
}

/// One line, in `limit` as a whole: a client that sends little by little must not hold its memory.
/// Only `ctl` lines may be long.
fn read_request(stream: impl Read, limit: Duration) -> Option<String> {
    let end = std::time::Instant::now() + limit;
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    loop {
        let part = reader.fill_buf().ok()?;
        let (taken, is_over) = match part.iter().position(|&b| b == b'\n') {
            Some(at) => (at + 1, true),
            None => (part.len(), part.is_empty()),
        };
        line.extend_from_slice(&part[..taken]);
        reader.consume(taken);
        // One byte over the limit tells a request that is too long apart from one that fits.
        let max = if line.starts_with(b"ctl ") { MAX_REQUEST } else { MAX_LINE };
        if is_over || line.len() > max {
            return String::from_utf8(line).ok();
        }
        if std::time::Instant::now() > end {
            return None;
        }
    }
}

/// One line within `limit` as a whole: a client that does not read must not hold its thread.
fn write_reply(stream: &UnixStream, reply: &impl serde::Serialize, limit: Duration) {
    let end = std::time::Instant::now() + limit;
    let text = format!("{}\n", serde_json::to_string(reply).unwrap_or_default());
    let mut left = text.as_bytes();
    while !left.is_empty() {
        let Some(time) = end.checked_duration_since(std::time::Instant::now()).filter(|time| !time.is_zero()) else { return };
        let _ = stream.set_write_timeout(Some(time));
        match (&*stream).write(left) {
            Ok(sent) if sent > 0 => left = &left[sent..],
            _ => return,
        }
    }
}

const WRITE_TIME: Duration = Duration::from_secs(5);

/// `ctl` requests served at once: each may be long, and wait a while for a page.
const MAX_SERVED: usize = 24 + MAX_WAITING;
/// Of those, the ones that only `listen` to other agents, which can last long.
pub const MAX_WAITING: usize = 16;
static SERVED: AtomicUsize = AtomicUsize::new(0);

/// The turn of one request, until it is dropped.
pub struct Turn<'a>(&'a AtomicUsize);

impl<'a> Turn<'a> {
    pub fn take(served: &'a AtomicUsize, max: usize) -> Option<Self> {
        let turn = Self(served);
        (served.fetch_add(1, Ordering::AcqRel) < max).then_some(turn)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn serve(app: tauri::AppHandle, mut stream: UnixStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut kind = [0; START];
    let Ok(files) = receive_start(&stream, &mut kind) else { return };
    let is_control = kind == *b"ctl ";
    let turn = if is_control { Turn::take(&SERVED, MAX_SERVED) } else { None };
    if is_control && turn.is_none() {
        return write_reply(&stream, &Reply::refused("too many commands at once; try again when one ends"), WRITE_TIME);
    }
    let Some(line) = read_request(kind.chain(&stream), Duration::from_secs(5)) else { return };
    if is_control {
        let reply = crate::control::answer(&app, &stream, &line, &files);
        return write_reply(&stream, &reply, WRITE_TIME);
    }
    if line.trim() == "focus" {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || raise(&handle));
        let _ = stream.write_all(b"ok\n");
        return;
    }
    let reply = match Some(line).filter(|l| l.len() <= MAX_LINE).and_then(|l| petctl::parse_request_line(&l)) {
        Some(request) => ask_window(&app, request),
        None => refused("unknown request"),
    };
    write_reply(&stream, &reply, WRITE_TIME);
}

/// Serves focus, pet and control requests while this window lives. Only the first capy window listens; later
/// ones leave the socket to it (and take over if it was left behind by a window that died).
pub fn listen(app: tauri::AppHandle) {
    let path = socket();
    if UnixStream::connect(&path).is_ok() {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
        // Never listen in a folder another user owns or can write to (the /tmp fallback).
        let mine = std::fs::metadata(dir).is_ok_and(|m| m.uid() == unsafe { libc::getuid() } && m.mode() & 0o022 == 0);
        if !mine {
            return eprintln!("capy: --focus disabled: {} is not private to this user", dir.display());
        }
    }
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(e) => return eprintln!("capy: --focus disabled: {e}"),
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    let spawned = std::thread::Builder::new().name("capy-focus".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            if !crate::askpass::same_user(&stream) {
                continue;
            }
            let app = app.clone();
            // One thread per request: a command waiting for the window never delays `--focus`.
            let _ = std::thread::Builder::new().name("capy-ui-sock".into()).spawn(move || serve(app, stream));
        }
    });
    if let Err(e) = spawned {
        eprintln!("capy: --focus disabled: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_one_line_with_the_limit_of_its_kind() {
        let read = |text: String| read_request(text.as_bytes(), Duration::from_secs(5)).map(|line| line.len());
        assert_eq!(read("focus\npet {}\n".into()), Some(6));
        assert_eq!(read("pet {}".into()), Some(6));
        assert_eq!(read(format!("ctl {}\n", "x".repeat(100_000))), Some(100_005));
        let long = read(format!("pet {}\n", "x".repeat(MAX_REQUEST))).unwrap();
        assert!(long > MAX_LINE && long < 64 * 1024, "{long}");
        assert!(read(format!("ctl {}\n", "x".repeat(MAX_REQUEST))).unwrap() > MAX_REQUEST);
    }

    #[test]
    fn only_some_requests_are_served_at_once() {
        let served = AtomicUsize::new(0);
        let mut turns: Vec<_> = (0..MAX_SERVED).map(|_| Turn::take(&served, MAX_SERVED).unwrap()).collect();
        assert!(Turn::take(&served, MAX_SERVED).is_none());
        turns.pop();
        assert!(Turn::take(&served, MAX_SERVED).is_some(), "the turn of the one that ended");
    }

    #[test]
    fn many_requests_that_wait_are_all_admitted() {
        let replies = Replies::<Reply>::default();
        std::thread::scope(|scope| {
            let waiting: Vec<_> = (0..RATE + 4).map(|_| scope.spawn(|| replies.admit_within(Duration::from_secs(5)))).collect();
            assert!(waiting.into_iter().all(|one| one.join().unwrap().is_ok()));
        });
        for _ in 0..RATE {
            let _ = replies.admit();
        }
        assert!(replies.admit_within(Duration::ZERO).is_err());
    }

    #[test]
    fn a_client_that_does_not_read_is_left() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let start = std::time::Instant::now();
        write_reply(&ours, &"x".repeat(4 << 20), Duration::from_millis(200));
        assert!(start.elapsed() < Duration::from_secs(2));
        drop(theirs);
        let (ours, theirs) = UnixStream::pair().unwrap();
        write_reply(&ours, &"hi", Duration::from_secs(1));
        assert_eq!(read_request(&theirs, Duration::from_secs(1)).as_deref(), Some("\"hi\"\n"));
    }

    #[test]
    fn a_slow_client_does_not_hold_its_memory() {
        struct Slow;
        impl Read for Slow {
            fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
                std::thread::sleep(Duration::from_millis(10));
                into[0] = b'a';
                Ok(1)
            }
        }
        assert_eq!(read_request(Slow, Duration::from_millis(50)), None);
    }
}
