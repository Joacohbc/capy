//! Remote SSH workspace manager: host probing, atomic `capyd` auto-bootstrap (GitHub Releases
//! with offline stdin-upload fallback) and stateless `capyd --workspace-stdio` RPC client pool.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use capy_core::ssh::{
    build_ssh_command, classify_ssh_failure, control_dir, ensure_control_dir, needs_install, parse_probe_output,
    parse_ssh_config, parse_target, remote_capyd_path, verify_installed, RemoteProbe, SshConfigHost, SshFailureKind,
    SshTarget, PROBE_SCRIPT,
};
use capy_proto::PROTOCOL_VERSION;
use capy_rpc::client::{ConnectError, Connection, Connector, EventSink, LinkState, RpcClient};
use capy_rpc::{RpcRequest, RpcResponse, WORKSPACE_RPC_VERSION};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};

use crate::askpass::AskpassServer;
use capy_host::daemon::{daemon_binary, DaemonPool};

use crate::daemon::SshDaemon;

const REPO: &str = "Joacohbc/capy";
const MAX_SSH_STDERR: u64 = 64 * 1024;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Kills the `ssh` child when the RPC connection it carries is discarded.
struct SshChild(Child);

impl Drop for SshChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Opens `ssh <host> capyd --workspace-stdio` over the shared ControlMaster.
struct SshWorkerConnector {
    target: SshTarget,
    capyd_path: String,
    askpass: Arc<AskpassServer>,
}

impl Connector for SshWorkerConnector {
    fn connect(&self) -> Result<Connection, ConnectError> {
        let ctl = control_dir();
        ensure_control_dir(&ctl).map_err(|e| ConnectError::retryable(format!("no se pudo preparar el directorio SSH: {e}")))?;
        let mut cmd = build_ssh_command(
            &self.target,
            &ctl,
            &[self.capyd_path.as_str(), "--workspace-stdio"],
            Some(self.askpass.env_pair()),
        );
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| ConnectError::retryable(format!("no se pudo abrir el worker remoto: {e}")))?;
        let stdin = child.stdin.take().ok_or_else(|| ConnectError::retryable("worker remoto sin stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| ConnectError::retryable("worker remoto sin stdout"))?;
        let stderr = child.stderr.take().map(|err| {
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = err.take(MAX_SSH_STDERR).read_to_string(&mut text);
                text
            })
        });
        Ok(Connection {
            reader: Box::new(stdout),
            writer: Box::new(stdin),
            guard: Some(Box::new(SshChild(child))),
            diagnose: Some(Box::new(move |e: ConnectError| {
                let text = stderr.and_then(|h| h.join().ok()).unwrap_or_default();
                let text = text.trim();
                if text.is_empty() {
                    return e;
                }
                match classify_ssh_failure(text) {
                    SshFailureKind::AuthFailed => ConnectError::fatal(format!("autenticación SSH rechazada: {text}")),
                    SshFailureKind::HostKeyFailed => ConnectError::fatal(format!("verificación de clave de host fallida: {text}")),
                    _ => ConnectError { message: format!("error SSH: {text}"), fatal: e.fatal },
                }
            })),
        })
    }
}

type SearchChannel = Arc<Mutex<Option<(u64, capy_host::Channel)>>>;

/// Routes worker push events to the WebView: watcher changes as app events, search results to
/// the channel of the search that is still current.
struct TauriSink {
    host: String,
    app: AppHandle,
    search: SearchChannel,
}

impl TauriSink {
    fn to_search(&self, id: u64, event: Value) {
        if let Some((active_id, ch)) = lock(&self.search).as_ref() {
            if *active_id == id {
                let _ = ch.send(event);
            }
        }
    }
}

impl EventSink for TauriSink {
    fn event(&self, msg: RpcResponse) {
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
            RpcResponse::SearchFile { id, file } => self.to_search(id, json!({ "kind": "file", "id": id, "file": file })),
            RpcResponse::SearchDone { id, summary } => self.to_search(id, json!({ "kind": "done", "id": id, "summary": summary })),
            RpcResponse::SearchError { id, message } => self.to_search(id, json!({ "kind": "error", "id": id, "message": message })),
            RpcResponse::Polled { key, result } => {
                use tauri::Manager;
                if let Some(host) = self.app.try_state::<std::sync::Arc<capy_host::HostState>>() {
                    host.polls.deliver(Some(&self.host), &key, result);
                }
            }
            _ => {}
        }
    }

    fn connection(&self, state: LinkState) {
        // `Connected`/`Reconnecting` are reported by the PTY daemon link, which shares the same
        // ControlMaster; only a worker that gave up needs its own signal.
        if state == LinkState::Failed {
            let _ = self.app.emit("ssh-status", json!({ "host": self.host, "status": "error", "message": null }));
        }
    }
}

/// Workspace RPC worker of one SSH host. Connection handling lives in `capy_rpc::client`.
pub struct WorkspaceRpcClient {
    rpc: Arc<RpcClient>,
    search: SearchChannel,
}

impl WorkspaceRpcClient {
    pub fn new(
        host: String,
        target: SshTarget,
        capyd_path: String,
        askpass: Arc<AskpassServer>,
        app: AppHandle,
    ) -> Arc<Self> {
        let search: SearchChannel = Arc::new(Mutex::new(None));
        let rpc = RpcClient::new(
            SshWorkerConnector { target, capyd_path, askpass },
            TauriSink { host, app, search: search.clone() },
        );
        Arc::new(Self { rpc, search })
    }

    pub fn close(&self) {
        self.rpc.close();
        *lock(&self.search) = None;
    }

    pub fn rpc(&self) -> Arc<RpcClient> {
        self.rpc.clone()
    }

    pub fn ensure_connected(&self) -> Result<(), String> {
        self.rpc.ensure_connected().map_err(|e| e.message)
    }

    pub fn send(&self, msg: RpcRequest) -> Result<(), String> {
        self.rpc.send(msg)
    }

    pub fn start_search(
        &self,
        id: u64,
        root: String,
        query: String,
        options: capy_core::search::Options,
        events: capy_host::Channel,
    ) -> Result<(), String> {
        *lock(&self.search) = Some((id, events));
        self.rpc.send(RpcRequest::SearchStart { id, root, query, options })
    }

    pub fn cancel_search(&self) {
        *lock(&self.search) = None;
        let _ = self.rpc.send(RpcRequest::SearchCancel);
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

        let mut installed = false;
        let capyd_path = if needs_install(&probe, PROTOCOL_VERSION, WORKSPACE_RPC_VERSION) {
            self.emit_progress(&canonical, "installing");
            install_remote_capyd(&target, &ctl, &probe.arch, &self.askpass)?;
            installed = true;
            let after = run_probe(&target, &ctl, &self.askpass)?;
            verify_installed(&after, PROTOCOL_VERSION, WORKSPACE_RPC_VERSION)?;
            after.capyd_path.unwrap_or_else(|| remote_capyd_path(&probe.home))
        } else {
            probe.capyd_path.unwrap_or_else(|| remote_capyd_path(&probe.home))
        };

        self.emit_progress(&canonical, "connecting");
        // Connect and register the workspace RPC worker BEFORE `daemons.register_remote` emits
        // `ssh-status: connected`, so Explorer, Git and sidebar plugins never race `RemotePool::worker`.
        if let Some(prev) = lock(&self.workers).remove(&canonical) {
            prev.close();
        }
        let worker = WorkspaceRpcClient::new(
            canonical.clone(),
            target.clone(),
            capyd_path.clone(),
            self.askpass.clone(),
            self.app.clone(),
        );
        worker.ensure_connected()?;
        lock(&self.workers).insert(canonical.clone(), worker);

        if let Err(e) = daemons.register_remote(Box::new(SshDaemon {
            host: canonical.clone(),
            target,
            capyd_path,
            askpass: self.askpass.clone(),
            app: self.app.clone(),
        })) {
            self.disconnect(&canonical);
            return Err(e);
        }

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

    // Fallback: stream this build's own `capyd` when the architectures match (always the right
    // version), else a cached `capyd-linux-<arch>`, which `verify_installed` checks afterwards.
    let cached = cached_remote_binary(norm_arch);
    let bin_path = if std::env::consts::ARCH == norm_arch {
        daemon_binary()
    } else if cached.is_file() {
        cached
    } else {
        return Err(format!(
            "no se pudo descargar capyd para {norm_arch} en el servidor remoto (puedes dejar el binario en {} o instalarlo en ~/.local/bin/capyd)",
            cached.display()
        ));
    };
    let bytes = std::fs::read(&bin_path)
        .map_err(|e| format!("no se pudo leer el binario local capyd ({}): {e}", bin_path.display()))?;

    // stdin carries the raw binary, so the script goes as an argument (quoted by `build_ssh_command`).
    let upload_script = "set -eu; mkdir -p \"$HOME/.local/bin\"; TMP=\"$HOME/.local/bin/.capyd.tmp.$$\"; cat > \"$TMP\"; chmod 755 \"$TMP\"; mv -f \"$TMP\" \"$HOME/.local/bin/capyd\"";
    let mut cmd = build_ssh_command(target, ctl, &["sh", "-c", upload_script], Some(askpass.env_pair()));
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
/// Async so it never waits for the main thread: an `ordered` terminal command may be holding it
/// while ssh asks for this very password.
pub async fn ssh_askpass_reply(id: u64, answer: Option<String>, askpass: State<'_, Arc<AskpassServer>>) -> Result<(), String> {
    askpass.reply(id, answer);
    Ok(())
}
