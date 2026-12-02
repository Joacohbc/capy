//! `ui.sock`: the first capy window listens on it, next to capyd's socket, for two requests, each
//! one line from a process of the same user (`SO_PEERCRED`):
//! - `focus` (`capy --focus`): raise the window instead of opening another one (for a desktop
//!   shortcut); `--focus` opens a new window when nothing answers. A plain `capy` always opens one.
//! - `pet <json>` (`capy pet …`, `capy_core::petctl`): a command for the pets. The window gets it as
//!   the `pet-control` event and answers through `pet_control_reply`.

use capy_core::petctl::{self, PetReply, PetRequest};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, State};

/// How long a pet command waits for the window to answer, and how many it takes per second.
const PET_REPLY_TIMEOUT: Duration = Duration::from_secs(2);
const PET_RATE: usize = 20;
/// A request line longer than this is dropped (a `say` is at most 140 characters).
const MAX_LINE: u64 = 4096;

/// Pet commands waiting for the window's answer, by id, and when the last ones arrived.
#[derive(Default)]
pub struct PetReplies {
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, Sender<PetReply>>>,
    recent: Mutex<Option<petctl::RateWindow>>,
}

#[derive(Clone, serde::Serialize)]
struct PetControl {
    id: u64,
    request: PetRequest,
}

/// The window's answer to a `pet-control` event.
#[tauri::command]
pub fn pet_control_reply(replies: State<Arc<PetReplies>>, id: u64, reply: PetReply) {
    if let Some(tx) = replies.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
        let _ = tx.send(reply);
    }
}

fn refused(message: &str) -> PetReply {
    PetReply { ok: false, message: message.into(), pets: Vec::new() }
}

/// Whether one more pet command fits in the last second's budget.
fn within_rate(replies: &PetReplies) -> bool {
    let mut recent = replies.recent.lock().unwrap_or_else(|e| e.into_inner());
    recent.get_or_insert_with(|| petctl::RateWindow::new(PET_RATE, Duration::from_secs(1))).allow(Instant::now())
}

/// Connects to `ui.sock` only if a process of this same user serves it: another local user who
/// planted the folder (no `XDG_RUNTIME_DIR`, so it is under /tmp) must not get our requests.
fn connect_own() -> Option<UnixStream> {
    let stream = UnixStream::connect(socket()).ok()?;
    crate::askpass::same_user(&stream).then_some(stream)
}

/// Hands a pet command to the window and waits for its answer.
fn ask_window(app: &tauri::AppHandle, request: PetRequest) -> PetReply {
    let replies = app.state::<Arc<PetReplies>>();
    if !within_rate(&replies) {
        return refused("too many pet commands; try again in a second");
    }
    let id = replies.next.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    replies.waiting.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
    if app.emit("pet-control", PetControl { id, request }).is_err() {
        replies.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        return refused("capy could not reach its window");
    }
    let reply = rx.recv_timeout(PET_REPLY_TIMEOUT);
    replies.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    reply.unwrap_or_else(|_| refused("capy did not answer"))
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

fn serve(app: tauri::AppHandle, mut stream: UnixStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut line = String::new();
    if BufReader::new(&stream).take(MAX_LINE).read_line(&mut line).is_err() {
        return;
    }
    if line.trim() == "focus" {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || raise(&handle));
        let _ = stream.write_all(b"ok\n");
        return;
    }
    let reply = match petctl::parse_request_line(&line) {
        Some(request) => ask_window(&app, request),
        None => refused("unknown request"),
    };
    let _ = stream.write_all(format!("{}\n", serde_json::to_string(&reply).unwrap_or_default()).as_bytes());
}

/// Serves focus and pet requests while this window lives. Only the first capy window listens; later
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
            // One thread per request: a pet command waiting for the window never delays `--focus`.
            let _ = std::thread::Builder::new().name("capy-ui-sock".into()).spawn(move || serve(app, stream));
        }
    });
    if let Err(e) = spawned {
        eprintln!("capy: --focus disabled: {e}");
    }
}
