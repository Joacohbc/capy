//! Remote SSH workspace manager: host probing, atomic `capyd` auto-bootstrap (GitHub Releases
//! with offline stdin-upload fallback) and stateless `capyd --workspace-stdio` RPC client pool.

use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use capy_core::ssh::{
    build_ssh_command, classify_ssh_failure, control_dir, ensure_control_dir, parse_probe_output, parse_ssh_config,
    parse_target, RemoteProbe, SshConfigHost, SshFailureKind, SshTarget, PROBE_SCRIPT,
};
use capy_proto::PROTOCOL_VERSION;
use capy_rpc::{read_msg, request_id, write_msg, RpcId, RpcRequest, RpcResponse, WORKSPACE_RPC_VERSION};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, State};

use crate::askpass::AskpassServer;
use crate::daemon::{daemon_binary, DaemonPool};

const RPC_TIMEOUT: Duration = Duration::from_secs(30);
const REPO: &str = "Joacohbc/capy";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct ActiveRpc {
    writer: Box<dyn Write + Send>,
    child: Child,
}

impl Drop for ActiveRpc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct WorkspaceRpcClient {
    host: String,
    target: SshTarget,
    capyd_path: String,
    askpass: Arc<AskpassServer>,
    app: AppHandle,
    out: Mutex<Option<ActiveRpc>>,
    pending: Mutex<HashMap<RpcId, Sender<RpcResponse>>>,
    search_channel: Mutex<Option<(u64, Channel<Value>)>>,
    next_req: AtomicU64,
    closed: AtomicBool,
}

impl WorkspaceRpcClient {
    pub fn new(
        host: String,
        target: SshTarget,
        capyd_path: String,
        askpass: Arc<AskpassServer>,
        app: AppHandle,
    ) -> Arc<Self> {
        Arc::new(Self {
            host,
            target,
            capyd_path,
            askpass,
            app,
            out: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            search_channel: Mutex::new(None),
            next_req: AtomicU64::new(1),
            closed: AtomicBool::new(false),
        })
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        *lock(&self.out) = None;
        lock(&self.pending).clear();
        *lock(&self.search_channel) = None;
    }

    pub fn ensure_connected(self: &Arc<Self>) -> Result<(), String> {
        if self.closed.load(Ordering::Acquire) {
            return Err("worker remoto cerrado".into());
        }
        if lock(&self.out).is_some() {
            return Ok(());
        }
        let ctl = control_dir();
        ensure_control_dir(&ctl).map_err(|e| format!("no se pudo preparar el directorio SSH: {e}"))?;
        let mut cmd = build_ssh_command(
            &self.target,
            &ctl,
            &[self.capyd_path.as_str(), "--workspace-stdio"],
            Some(self.askpass.env_pair()),
        );
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|e| format!("no se pudo abrir el worker remoto: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("worker remoto sin stdin")?;
        let stdout = child.stdout.take().ok_or("worker remoto sin stdout")?;
        let mut reader = BufReader::new(stdout);

        write_msg(&mut stdin, &RpcRequest::Hello { version: WORKSPACE_RPC_VERSION })
            .map_err(|e| format!("no se pudo saludar al worker remoto: {e}"))?;
        match read_msg::<_, RpcResponse>(&mut reader)
            .map_err(|e| format!("el worker remoto no respondió al saludo: {e}"))?
        {
            RpcResponse::Welcome { .. } => {}
            RpcResponse::Error { message, .. } => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("el worker remoto rechazó la conexión: {message}"));
            }
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("respuesta inesperada del worker remoto: {other:?}"));
            }
        }

        *lock(&self.out) = Some(ActiveRpc { writer: Box::new(stdin), child });
        let me = self.clone();
        std::thread::Builder::new()
            .name(format!("capy-rpc-{}", self.host))
            .spawn(move || me.read_loop(reader))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn read_loop(self: Arc<Self>, mut input: BufReader<std::process::ChildStdout>) {
        while let Ok(msg) = read_msg::<_, RpcResponse>(&mut input) {
            self.dispatch(msg);
        }
        *lock(&self.out) = None;
        lock(&self.pending).clear();
    }

    fn dispatch(&self, msg: RpcResponse) {
        match msg {
            RpcResponse::FsChanged { dir } => {
                let _ = self.app.emit("fs-changed", dir);
            }
            RpcResponse::FileChanged { path } => {
                let _ = self.app.emit("file-changed", path);
            }
            RpcResponse::GitChanged => {
                let _ = self.app.emit("git-changed", ());
            }
            RpcResponse::SearchFile { id, file } => {
                if let Some((active_id, ch)) = lock(&self.search_channel).as_ref() {
                    if *active_id == id {
                        let _ = ch.send(json!({ "kind": "file", "id": id, "file": file }));
                    }
                }
            }
            RpcResponse::SearchDone { id, summary } => {
                if let Some((active_id, ch)) = lock(&self.search_channel).as_ref() {
                    if *active_id == id {
                        let _ = ch.send(json!({ "kind": "done", "id": id, "summary": summary }));
                    }
                }
            }
            RpcResponse::SearchError { id, message } => {
                if let Some((active_id, ch)) = lock(&self.search_channel).as_ref() {
                    if *active_id == id {
                        let _ = ch.send(json!({ "kind": "error", "id": id, "message": message }));
                    }
                }
            }
            other => {
                if let Some(req) = request_id(&other) {
                    if let Some(tx) = lock(&self.pending).remove(&req) {
                        let _ = tx.send(other);
                    }
                }
            }
        }
    }

    pub fn send(self: &Arc<Self>, msg: RpcRequest) -> Result<(), String> {
        self.ensure_connected()?;
        let mut out = lock(&self.out);
        let active = out.as_mut().ok_or("worker remoto desconectado")?;
        write_msg(&mut active.writer, &msg).map_err(|e| {
            *out = None;
            format!("error enviando al worker remoto: {e}")
        })
    }

    pub fn request(self: &Arc<Self>, build: impl FnOnce(RpcId) -> RpcRequest) -> Result<RpcResponse, String> {
        let req = self.next_req.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        lock(&self.pending).insert(req, tx);
        if let Err(e) = self.send(build(req)) {
            lock(&self.pending).remove(&req);
            return Err(e);
        }
        match rx.recv_timeout(RPC_TIMEOUT) {
            Ok(RpcResponse::Error { message, .. }) => Err(message),
            Ok(msg) => Ok(msg),
            Err(_) => {
                lock(&self.pending).remove(&req);
                Err("el servidor remoto no respondió a tiempo".into())
            }
        }
    }

    pub fn start_search(
        self: &Arc<Self>,
        id: u64,
        root: String,
        query: String,
        options: capy_core::search::Options,
        events: Channel<Value>,
    ) -> Result<(), String> {
        *lock(&self.search_channel) = Some((id, events));
        self.send(RpcRequest::SearchStart { id, root, query, options })
    }

    pub fn cancel_search(self: &Arc<Self>) {
        *lock(&self.search_channel) = None;
        let _ = self.send(RpcRequest::SearchCancel);
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SshConnectResult {
    pub host: String,
    pub home: String,
    pub arch: String,
    pub installed: bool,
    pub protocol_mismatch: Option<u32>,
}

pub struct RemotePool {
    workers: Mutex<HashMap<String, Arc<WorkspaceRpcClient>>>,
    askpass: Arc<AskpassServer>,
    app: AppHandle,
}

impl RemotePool {
    pub fn new(askpass: Arc<AskpassServer>, app: AppHandle) -> Arc<Self> {
        Arc::new(Self {
            workers: Mutex::new(HashMap::new()),
            askpass,
            app,
        })
    }

    pub fn worker(&self, host: &str) -> Result<Arc<WorkspaceRpcClient>, String> {
        lock(&self.workers)
            .get(host)
            .cloned()
            .ok_or_else(|| format!("host SSH no conectado: {host}"))
    }

    pub fn disconnect(&self, host: &str) {
        if let Some(worker) = lock(&self.workers).remove(host) {
            worker.close();
        }
    }

    fn emit_progress(&self, host: &str, stage: &str) {
        let _ = self.app.emit("ssh-progress", json!({ "host": host, "stage": stage }));
    }

    pub fn connect_and_bootstrap(
        &self,
        raw_host: &str,
        force_restart_daemon: bool,
        daemons: &Arc<DaemonPool>,
    ) -> Result<SshConnectResult, String> {
        let target = parse_target(raw_host)?;
        let canonical = target.canonical();
        let ctl = control_dir();
        ensure_control_dir(&ctl).map_err(|e| format!("no se pudo preparar el directorio SSH: {e}"))?;

        self.emit_progress(&canonical, "probing");
        let probe = run_probe(&target, &ctl, &self.askpass)?;

        // If a remote daemon is running with an incompatible PTY protocol version, ask before stopping it.
        let proto_mismatch = probe.protocol_version.filter(|&v| v != PROTOCOL_VERSION);
        if let Some(remote_ver) = proto_mismatch {
            if !force_restart_daemon {
                return Ok(SshConnectResult {
                    host: canonical,
                    home: probe.home,
                    arch: probe.arch,
                    installed: false,
                    protocol_mismatch: Some(remote_ver),
                });
            }
            self.emit_progress(&canonical, "stopping_old_daemon");
            let _ = run_ssh_command_checked(&target, &ctl, &["pkill", "-TERM", "-x", "capyd"], &self.askpass);
            std::thread::sleep(Duration::from_millis(400));
        }

        let needs_install = probe.capyd_path.is_none()
            || probe.protocol_version != Some(PROTOCOL_VERSION)
            || probe.workspace_rpc_version != Some(WORKSPACE_RPC_VERSION);

        let mut installed = false;
        let capyd_path = if needs_install {
            self.emit_progress(&canonical, "installing");
            install_remote_capyd(&target, &ctl, &probe.arch, &self.askpass)?;
            installed = true;
            format!("{}/.local/bin/capyd", probe.home.trim_end_matches('/'))
        } else {
            probe.capyd_path.unwrap_or_else(|| format!("{}/.local/bin/capyd", probe.home.trim_end_matches('/')))
        };

        self.emit_progress(&canonical, "connecting");
        daemons.register_remote(
            canonical.clone(),
            target.clone(),
            capyd_path.clone(),
            self.askpass.clone(),
            self.app.clone(),
        )?;

        if let Some(prev) = lock(&self.workers).remove(&canonical) {
            prev.close();
        }
        let worker = WorkspaceRpcClient::new(
            canonical.clone(),
            target,
            capyd_path,
            self.askpass.clone(),
            self.app.clone(),
        );
        worker.ensure_connected()?;
        lock(&self.workers).insert(canonical.clone(), worker);

        self.emit_progress(&canonical, "ready");
        Ok(SshConnectResult {
            host: canonical,
            home: probe.home,
            arch: probe.arch,
            installed,
            protocol_mismatch: None,
        })
    }
}

fn run_probe(target: &SshTarget, ctl: &PathBuf, askpass: &Arc<AskpassServer>) -> Result<RemoteProbe, String> {
    let stdout = run_ssh_script(target, ctl, PROBE_SCRIPT, askpass)?;
    parse_probe_output(&stdout)
}

/// Runs a POSIX sh script over SSH via `sh -s` on stdin so OpenSSH's space-joining of remote
/// arguments never mangles quoting regardless of the remote user's login shell.
fn run_ssh_script(
    target: &SshTarget,
    ctl: &PathBuf,
    script: &str,
    askpass: &Arc<AskpassServer>,
) -> Result<String, String> {
    let mut cmd = build_ssh_command(target, ctl, &["sh", "-s"], Some(askpass.env_pair()));
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("no se pudo ejecutar ssh: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(script.as_bytes());
        let _ = stdin.write_all(b"\n");
    }
    let output = child.wait_with_output().map_err(|e| format!("error esperando ssh: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let kind = classify_ssh_failure(&stderr);
        return match kind {
            SshFailureKind::AuthFailed => Err(format!("autenticación SSH rechazada: {stderr}")),
            SshFailureKind::HostKeyFailed => Err(format!("verificación de clave de host fallida: {stderr}")),
            _ => Err(if stderr.is_empty() { "comando SSH falló".into() } else { format!("error SSH: {stderr}") }),
        };
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_ssh_command_checked(
    target: &SshTarget,
    ctl: &PathBuf,
    remote_cmd: &[&str],
    askpass: &Arc<AskpassServer>,
) -> Result<String, String> {
    let mut cmd = build_ssh_command(target, ctl, remote_cmd, Some(askpass.env_pair()));
    let output = cmd.output().map_err(|e| format!("no se pudo ejecutar ssh: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() { "comando SSH falló".into() } else { stderr });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn cached_remote_binary(arch: &str) -> PathBuf {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    cache.join("capy").join("remote-bin").join(format!("capyd-linux-{arch}"))
}

/// Installs `~/.local/bin/capyd` atomically on the remote Linux host:
/// 1) If this is a CI release build (`CAPY_RELEASE`), attempts remote GitHub Release download with sha256 verification.
/// 2) Falls back to streaming a cached or local `capyd` binary over SSH stdin (offline servers & local dev builds).
fn install_remote_capyd(
    target: &SshTarget,
    ctl: &PathBuf,
    remote_arch: &str,
    askpass: &Arc<AskpassServer>,
) -> Result<(), String> {
    let norm_arch = match remote_arch {
        "x86_64" | "amd64" => "x86_64",
        "aarch64" | "arm64" => "aarch64",
        other => return Err(format!("arquitectura remota no soportada: {other} (solo x86_64 y aarch64)")),
    };

    if let Some(release_ver) = option_env!("CAPY_RELEASE") {
        let dl_script = format!(
            "set -eu; TMP=$(mktemp -d); trap 'rm -rf \"$TMP\"' EXIT; \
             URL=\"https://github.com/{REPO}/releases/download/v{release_ver}/capyd-{release_ver}-linux-{norm_arch}.tar.gz\"; \
             if command -v curl >/dev/null 2>&1; then \
               curl -fsSL \"$URL\" -o \"$TMP/capyd.tar.gz\" && curl -fsSL \"$URL.sha256\" -o \"$TMP/capyd.tar.gz.sha256\"; \
             elif command -v wget >/dev/null 2>&1; then \
               wget -qO \"$TMP/capyd.tar.gz\" \"$URL\" && wget -qO \"$TMP/capyd.tar.gz.sha256\" \"$URL.sha256\"; \
             else exit 1; fi; \
             (cd \"$TMP\" && sed 's/capyd-[^ ]*\\.tar\\.gz/capyd.tar.gz/' capyd.tar.gz.sha256 | sha256sum -c - >/dev/null); \
             tar -xzf \"$TMP/capyd.tar.gz\" -C \"$TMP\"; \
             mkdir -p \"$HOME/.local/bin\"; \
             install -m 755 \"$TMP/capyd\" \"$HOME/.local/bin/.capyd.tmp.$$\"; \
             mv -f \"$HOME/.local/bin/.capyd.tmp.$$\" \"$HOME/.local/bin/capyd\""
        );
        if run_ssh_script(target, ctl, &dl_script, askpass).is_ok() {
            return Ok(());
        }
    }

    // Fallback: stream a cached `capyd-linux-<arch>` or the local `capyd` binary over SSH stdin.
    let cached = cached_remote_binary(norm_arch);
    let bin_path = if cached.is_file() {
        cached
    } else if std::env::consts::ARCH == norm_arch {
        daemon_binary()
    } else {
        return Err(format!(
            "no se pudo descargar capyd para {norm_arch} en el servidor remoto (puedes dejar el binario en {} o instalarlo en ~/.local/bin/capyd)",
            cached.display()
        ));
    };
    let bytes = std::fs::read(&bin_path)
        .map_err(|e| format!("no se pudo leer el binario local capyd ({}): {e}", bin_path.display()))?;

    // Single-quoted for OpenSSH's remote shell invocation so stdin carries the raw binary payload.
    let upload_cmd = "sh -c 'set -eu; mkdir -p \"$HOME/.local/bin\"; TMP=\"$HOME/.local/bin/.capyd.tmp.$$\"; cat > \"$TMP\"; chmod 755 \"$TMP\"; mv -f \"$TMP\" \"$HOME/.local/bin/capyd\"'";
    let mut cmd = build_ssh_command(target, ctl, &[upload_cmd], Some(askpass.env_pair()));
    cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("no se pudo iniciar la subida de capyd por SSH: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&bytes)
            .map_err(|e| format!("error enviando capyd al servidor remoto: {e}"))?;
    }
    let mut stderr = String::new();
    if let Some(mut err) = child.stderr.take() {
        let _ = err.read_to_string(&mut stderr);
    }
    let status = child.wait().map_err(|e| format!("error esperando subida de capyd: {e}"))?;
    if !status.success() {
        return Err(format!("falló la instalación remota de capyd: {}", stderr.trim()));
    }
    Ok(())
}

#[tauri::command]
pub fn ssh_config_hosts() -> Vec<SshConfigHost> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    parse_ssh_config(&home.join(".ssh/config"))
}

#[tauri::command]
pub async fn ssh_connect(
    host: String,
    force_restart_daemon: Option<bool>,
    remotes: State<'_, Arc<RemotePool>>,
    daemons: State<'_, Arc<DaemonPool>>,
) -> Result<SshConnectResult, String> {
    let remotes = remotes.inner().clone();
    let daemons = daemons.inner().clone();
    let force = force_restart_daemon.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || remotes.connect_and_bootstrap(&host, force, &daemons))
        .await
        .map_err(|e| format!("error interno al conectar por SSH: {e}"))?
}

#[tauri::command]
pub fn ssh_disconnect(
    host: String,
    remotes: State<'_, Arc<RemotePool>>,
    daemons: State<'_, Arc<DaemonPool>>,
) {
    remotes.disconnect(&host);
    daemons.disconnect(&host);
}

#[tauri::command]
pub async fn ssh_reconnect(
    host: String,
    remotes: State<'_, Arc<RemotePool>>,
    daemons: State<'_, Arc<DaemonPool>>,
) -> Result<SshConnectResult, String> {
    let remotes = remotes.inner().clone();
    let daemons = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || remotes.connect_and_bootstrap(&host, false, &daemons))
        .await
        .map_err(|e| format!("error interno al reconectar por SSH: {e}"))?
}

#[tauri::command]
pub fn ssh_askpass_reply(id: u64, answer: Option<String>, askpass: State<'_, Arc<AskpassServer>>) {
    askpass.reply(id, answer);
}
