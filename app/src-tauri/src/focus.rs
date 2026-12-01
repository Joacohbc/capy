//! `capy --focus`: raise the capy window that is already open instead of opening another one
//! (for a desktop shortcut). The first capy window listens on `ui.sock` next to capyd's socket;
//! `--focus` connects there, asks it to raise its window and exits, or opens a new window when
//! nothing answers. A plain `capy` always opens a new window.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;
use tauri::Manager;

fn socket() -> PathBuf {
    capy_proto::default_socket_path().with_file_name("ui.sock")
}

/// Asks a running capy to raise its window; true when one answered.
pub fn focus_running() -> bool {
    let Ok(mut stream) = UnixStream::connect(socket()) else { return false };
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

/// Serves focus requests while this window lives. Only the first capy window listens; later
/// ones leave the socket to it (and take over if it was left behind by a window that died).
pub fn listen(app: tauri::AppHandle) {
    let path = socket();
    if UnixStream::connect(&path).is_ok() {
        return;
    }
    let _ = std::fs::remove_file(&path);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(e) => return eprintln!("capy: --focus disabled: {e}"),
    };
    let spawned = std::thread::Builder::new().name("capy-focus".into()).spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_err() || line.trim() != "focus" {
                continue;
            }
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || raise(&handle));
            let _ = stream.write_all(b"ok\n");
        }
    });
    if let Err(e) = spawned {
        eprintln!("capy: --focus disabled: {e}");
    }
}
