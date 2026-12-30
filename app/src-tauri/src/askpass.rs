//! Local `SSH_ASKPASS` bridge: when `ssh` needs a passphrase, password or host-key confirmation,
//! it executes `capy` with `CAPY_ASKPASS=1` + `CAPY_ASKPASS_TOKEN`. That helper connects to our
//! `0600` Unix socket (`SO_PEERCRED` same-uid + token check) so the UI can prompt the user natively.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

const REPLY_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Serialize, Deserialize)]
struct AskRequest {
    token: String,
    prompt: String,
}

#[derive(Serialize, Deserialize)]
struct AskReply {
    ok: bool,
    answer: Option<String>,
}

pub struct AskpassServer {
    token: String,
    exe: PathBuf,
    next_id: AtomicU64,
    pending: Mutex<HashMap<u64, Sender<Option<String>>>>,
}

impl AskpassServer {
    pub fn start(app: AppHandle) -> Arc<Self> {
        let token = random_token();
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("capy"));
        let server = Arc::new(Self {
            token,
            exe,
            next_id: AtomicU64::new(1),
            pending: Mutex::new(HashMap::new()),
        });
        let me = server.clone();
        std::thread::Builder::new()
            .name("capy-askpass".into())
            .spawn(move || me.listen(app))
            .ok();
        server
    }

    pub fn env_pair(&self) -> (&Path, &str) {
        (&self.exe, &self.token)
    }

    pub fn reply(&self, id: u64, answer: Option<String>) {
        if let Some(tx) = self.pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
            let _ = tx.send(answer);
        }
    }

    fn listen(self: Arc<Self>, app: AppHandle) {
        let socket = socket_path();
        if let Some(dir) = socket.parent() {
            let _ = fs::create_dir_all(dir);
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
        let _ = fs::remove_file(&socket);
        let Ok(listener) = UnixListener::bind(&socket) else {
            eprintln!("capy: cannot bind askpass socket {}", socket.display());
            return;
        };
        let _ = fs::set_permissions(&socket, fs::Permissions::from_mode(0o600));
        for stream in listener.incoming().flatten() {
            if !same_user(&stream) {
                continue;
            }
            let me = self.clone();
            let app = app.clone();
            std::thread::spawn(move || me.handle_client(stream, app));
        }
    }

    fn handle_client(&self, mut stream: UnixStream, app: AppHandle) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut line = String::new();
        let Ok(mut reader) = stream.try_clone().map(BufReader::new) else { return };
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let Ok(req) = serde_json::from_str::<AskRequest>(&line) else { return };
        if req.token != self.token {
            return;
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
        let lower = req.prompt.to_lowercase();
        let confirm = lower.contains("(yes/no") || lower.contains("continue connecting");
        let _ = app.emit(
            "ssh-askpass",
            serde_json::json!({ "id": id, "prompt": req.prompt, "secret": !confirm, "confirm": confirm }),
        );
        let answer = rx.recv_timeout(REPLY_TIMEOUT).ok().flatten();
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        let reply = AskReply { ok: answer.is_some(), answer };
        if let Ok(mut json) = serde_json::to_string(&reply) {
            json.push('\n');
            let _ = stream.write_all(json.as_bytes());
            let _ = stream.flush();
        }
    }
}

/// Entrypoint when OpenSSH invokes `capy` as `SSH_ASKPASS` (`CAPY_ASKPASS=1`).
pub fn run_helper() -> i32 {
    let Ok(token) = std::env::var("CAPY_ASKPASS_TOKEN") else { return 1 };
    let prompt = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let Ok(mut stream) = UnixStream::connect(socket_path()) else { return 1 };
    let _ = stream.set_read_timeout(Some(REPLY_TIMEOUT + Duration::from_secs(5)));
    let Ok(mut line) = serde_json::to_string(&AskRequest { token, prompt }) else { return 1 };
    line.push('\n');
    if stream.write_all(line.as_bytes()).is_err() || stream.flush().is_err() {
        return 1;
    }
    let mut reply_line = String::new();
    if BufReader::new(stream).read_line(&mut reply_line).is_err() {
        return 1;
    }
    let Ok(reply) = serde_json::from_str::<AskReply>(&reply_line) else { return 1 };
    if !reply.ok {
        return 1;
    }
    if let Some(answer) = reply.answer {
        println!("{answer}");
        0
    } else {
        1
    }
}

pub fn socket_path() -> PathBuf {
    capy_proto::default_socket_path().with_file_name("askpass.sock")
}

fn random_token() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut bytes);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The process at the other end of a local socket, as the kernel saw it.
pub(crate) fn peer(stream: &UnixStream) -> Option<libc::ucred> {
    let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let ok = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    } == 0;
    ok.then_some(cred)
}

pub(crate) fn same_user(stream: &UnixStream) -> bool {
    peer(stream).is_some_and(|cred| cred.uid == unsafe { libc::getuid() })
}
