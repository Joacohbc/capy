//! Connection pool from the UI process to local and SSH-remote `capyd` daemons:
//! request/response, event routing, agent aggregation and fail2ban-safe auto-reconnect.

use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use capy_core::ssh::{build_ssh_command, classify_ssh_failure, control_dir, ensure_control_dir, SshFailureKind, SshTarget};
use capy_proto::{read_msg, write_msg, AgentSpec, ClientMsg, DaemonMsg, RequestId, SessionId, PROTOCOL_VERSION};
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter};

use crate::askpass::AskpassServer;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct ActiveTransport {
    writer: Box<dyn Write + Send>,
    child: Option<Child>,
}

impl Drop for ActiveTransport {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

enum Endpoint {
    Local {
        socket: PathBuf,
    },
    Remote {
        host: String,
        target: SshTarget,
        capyd_path: String,
        askpass: Arc<AskpassServer>,
        app: AppHandle,
    },
}

pub struct DaemonClient {
    endpoint: Endpoint,
    out: Mutex<Option<ActiveTransport>>,
    pending: Mutex<HashMap<RequestId, Sender<DaemonMsg>>>,
    listeners: Mutex<HashMap<SessionId, Channel<Value>>>,
    next_req: AtomicU64,
    reconnecting: Mutex<bool>,
    closed: AtomicBool,
    /// Receives agent changes for every session, attached or not (agents sidebar).
    agent_listener: Arc<Mutex<Option<Channel<Value>>>>,
    /// Last agent list from agents.json, re-sent after reconnecting to a fresh daemon.
    agents: Arc<Mutex<Option<Vec<AgentSpec>>>>,
}

impl DaemonClient {
    pub fn local(
        agent_listener: Arc<Mutex<Option<Channel<Value>>>>,
        agents: Arc<Mutex<Option<Vec<AgentSpec>>>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            endpoint: Endpoint::Local { socket: capy_proto::default_socket_path() },
            out: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            listeners: Mutex::new(HashMap::new()),
            next_req: AtomicU64::new(1),
            reconnecting: Mutex::new(false),
            closed: AtomicBool::new(false),
            agent_listener,
            agents,
        })
    }

    pub fn remote(
        host: String,
        target: SshTarget,
        capyd_path: String,
        askpass: Arc<AskpassServer>,
        app: AppHandle,
        agent_listener: Arc<Mutex<Option<Channel<Value>>>>,
        agents: Arc<Mutex<Option<Vec<AgentSpec>>>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            endpoint: Endpoint::Remote { host, target, capyd_path, askpass, app },
            out: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            listeners: Mutex::new(HashMap::new()),
            next_req: AtomicU64::new(1),
            reconnecting: Mutex::new(false),
            closed: AtomicBool::new(false),
            agent_listener,
            agents,
        })
    }

    pub fn host_name(&self) -> Option<&str> {
        match &self.endpoint {
            Endpoint::Local { .. } => None,
            Endpoint::Remote { host, .. } => Some(host.as_str()),
        }
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        *lock(&self.out) = None;
        lock(&self.pending).clear();
    }

    fn emit_remote_status(&self, status: &str, message: Option<&str>) {
        if let Endpoint::Remote { host, app, .. } = &self.endpoint {
            let _ = app.emit("ssh-status", json!({ "host": host, "status": status, "message": message }));
        }
    }

    pub fn ensure_connected(self: &Arc<Self>) -> Result<(), String> {
        if self.closed.load(Ordering::Acquire) {
            return Err("conexión cerrada".into());
        }
        if lock(&self.out).is_some() {
            return Ok(());
        }
        let (mut reader, mut writer, child, stderr_buf) = match &self.endpoint {
            Endpoint::Local { socket } => {
                let stream = connect_or_spawn(socket)?;
                let r: Box<dyn Read + Send> = Box::new(stream.try_clone().map_err(|e| e.to_string())?);
                let w: Box<dyn Write + Send> = Box::new(stream);
                (BufReader::new(r), w, None, None)
            }
            Endpoint::Remote { target, capyd_path, askpass, .. } => {
                let ctl = control_dir();
                ensure_control_dir(&ctl).map_err(|e| format!("no se pudo preparar el directorio SSH: {e}"))?;
                let mut cmd = build_ssh_command(target, &ctl, &[capyd_path.as_str(), "--stdio"], Some(askpass.env_pair()));
                cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
                let mut child = cmd.spawn().map_err(|e| format!("no se pudo iniciar ssh: {e}"))?;
                let stdin = child.stdin.take().ok_or("ssh sin stdin")?;
                let stdout = child.stdout.take().ok_or("ssh sin stdout")?;
                let stderr = child.stderr.take();
                let buf = Arc::new(Mutex::new(String::new()));
                if let Some(mut err_pipe) = stderr {
                    let b = buf.clone();
                    std::thread::spawn(move || {
                        let mut s = String::new();
                        let _ = err_pipe.read_to_string(&mut s);
                        *lock(&b) = s;
                    });
                }
                (BufReader::new(Box::new(stdout) as Box<dyn Read + Send>), Box::new(stdin) as Box<dyn Write + Send>, Some(child), Some(buf))
            }
        };

        let hello_res = write_msg(&mut writer, &ClientMsg::Hello { version: PROTOCOL_VERSION, client: "capy".into() })
            .and_then(|_| read_msg::<_, DaemonMsg>(&mut reader));

        let reply = match hello_res {
            Ok(msg) => msg,
            Err(e) => {
                if let Some(mut c) = child {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                if let Some(buf) = stderr_buf {
                    std::thread::sleep(Duration::from_millis(50));
                    let err_text = lock(&buf).trim().to_owned();
                    if !err_text.is_empty() {
                        let kind = classify_ssh_failure(&err_text);
                        if matches!(kind, SshFailureKind::AuthFailed | SshFailureKind::HostKeyFailed) {
                            self.emit_remote_status("auth_error", Some(&err_text));
                            return Err(format!("SSH_AUTH_ERROR:{err_text}"));
                        }
                        self.emit_remote_status("error", Some(&err_text));
                        return Err(format!("error SSH: {err_text}"));
                    }
                }
                return Err(e.to_string());
            }
        };

        match reply {
            DaemonMsg::Welcome { .. } => {}
            DaemonMsg::Error { message, .. } if message.starts_with("protocol mismatch") => {
                if let Some(mut c) = child {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                return Err(format!("{message}. Un capyd de otra versión sigue corriendo: cierra sus terminales y ejecuta `pkill capyd`."));
            }
            DaemonMsg::Error { message, .. } => {
                if let Some(mut c) = child {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                return Err(format!("el daemon rechazó la conexión: {message}"));
            }
            other => {
                if let Some(mut c) = child {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                return Err(format!("respuesta inesperada del daemon: {other:?}"));
            }
        }

        if let Some(agents) = lock(&self.agents).clone() {
            write_msg(&mut writer, &ClientMsg::SetAgents { agents }).map_err(|e| e.to_string())?;
        }
        *lock(&self.out) = Some(ActiveTransport { writer, child });
        self.emit_remote_status("connected", None);

        let me = self.clone();
        std::thread::Builder::new()
            .name("capyd-reader".into())
            .spawn(move || me.read_loop(reader))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn read_loop(self: Arc<Self>, mut input: BufReader<Box<dyn Read + Send>>) {
        while let Ok(msg) = read_msg::<_, DaemonMsg>(&mut input) {
            self.dispatch(msg);
        }
        *lock(&self.out) = None;
        lock(&self.pending).clear();
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        self.broadcast(json!({ "kind": "disconnected" }));
        self.emit_remote_status("reconnecting", None);
        self.spawn_reconnect();
    }

    fn dispatch(&self, msg: DaemonMsg) {
        let host = self.host_name();
        let (session, event) = match &msg {
            DaemonMsg::Dirty { id } => (*id, json!({ "kind": "dirty" })),
            DaemonMsg::Exited { id, code } => (*id, json!({ "kind": "exited", "code": code })),
            DaemonMsg::Title { id, title } => (*id, json!({ "kind": "title", "title": title })),
            DaemonMsg::Bell { id } => (*id, json!({ "kind": "bell" })),
            DaemonMsg::Agent { id, agent, state } => {
                let event = json!({ "kind": "agent", "host": host, "id": id, "agent": agent, "state": state });
                if let Some(channel) = lock(&self.agent_listener).as_ref() {
                    let _ = channel.send(event.clone());
                }
                (*id, event)
            }
            _ => {
                if let Some(req) = request_id(&msg) {
                    if let Some(tx) = lock(&self.pending).remove(&req) {
                        let _ = tx.send(msg);
                    }
                }
                return;
            }
        };
        if let Some(channel) = lock(&self.listeners).get(&session) {
            let _ = channel.send(event);
        }
    }

    fn broadcast(&self, event: Value) {
        for channel in lock(&self.listeners).values() {
            let _ = channel.send(event.clone());
        }
    }

    fn spawn_reconnect(self: Arc<Self>) {
        {
            let mut busy = lock(&self.reconnecting);
            if *busy {
                return;
            }
            *busy = true;
        }
        std::thread::spawn(move || {
            let mut delay = Duration::from_millis(200);
            loop {
                if self.closed.load(Ordering::Acquire) {
                    *lock(&self.reconnecting) = false;
                    return;
                }
                match self.ensure_connected() {
                    Ok(()) => break,
                    Err(e) if e.starts_with("SSH_AUTH_ERROR:") => {
                        // Never retry authentication/host-key failures in a loop (protects against fail2ban).
                        *lock(&self.reconnecting) = false;
                        return;
                    }
                    Err(_) => {
                        std::thread::sleep(delay);
                        delay = (delay * 2).min(Duration::from_secs(10));
                    }
                }
            }
            *lock(&self.reconnecting) = false;
            let ids: Vec<SessionId> = lock(&self.listeners).keys().copied().collect();
            for id in ids {
                let event = match self.request(|req| ClientMsg::Attach { req, id }) {
                    Ok(_) => json!({ "kind": "reconnected" }),
                    Err(_) => json!({ "kind": "gone" }),
                };
                if let Some(channel) = lock(&self.listeners).get(&id) {
                    let _ = channel.send(event);
                }
            }
        });
    }

    pub fn listen(&self, id: SessionId, channel: Channel<Value>) {
        lock(&self.listeners).insert(id, channel);
    }

    pub fn unlisten(&self, id: SessionId) {
        lock(&self.listeners).remove(&id);
    }

    pub fn send(self: &Arc<Self>, msg: ClientMsg) -> Result<(), String> {
        self.ensure_connected()?;
        let mut out = lock(&self.out);
        let transport = out.as_mut().ok_or("daemon desconectado")?;
        write_msg(&mut transport.writer, &msg).map_err(|e| {
            *out = None;
            e.to_string()
        })
    }

    pub fn request(self: &Arc<Self>, build: impl FnOnce(RequestId) -> ClientMsg) -> Result<DaemonMsg, String> {
        let req = self.next_req.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        lock(&self.pending).insert(req, tx);
        if let Err(e) = self.send(build(req)) {
            lock(&self.pending).remove(&req);
            return Err(e);
        }
        match rx.recv_timeout(REQUEST_TIMEOUT) {
            Ok(DaemonMsg::Error { message, .. }) => Err(message),
            Ok(msg) => Ok(msg),
            Err(_) => {
                lock(&self.pending).remove(&req);
                Err("el daemon no respondió a tiempo".into())
            }
        }
    }
}

/// Manages the local `DaemonClient` plus one `DaemonClient` per connected SSH host.
pub struct DaemonPool {
    local: Arc<DaemonClient>,
    remotes: Mutex<HashMap<String, Arc<DaemonClient>>>,
    agent_listener: Arc<Mutex<Option<Channel<Value>>>>,
    agents: Arc<Mutex<Option<Vec<AgentSpec>>>>,
}

impl DaemonPool {
    pub fn new() -> Arc<Self> {
        let agent_listener = Arc::new(Mutex::new(None));
        let agents = Arc::new(Mutex::new(None));
        let local = DaemonClient::local(agent_listener.clone(), agents.clone());
        Arc::new(Self {
            local,
            remotes: Mutex::new(HashMap::new()),
            agent_listener,
            agents,
        })
    }

    pub fn get(&self, host: Option<&str>) -> Result<Arc<DaemonClient>, String> {
        match host {
            None | Some("") => Ok(self.local.clone()),
            Some(h) => lock(&self.remotes)
                .get(h)
                .cloned()
                .ok_or_else(|| format!("host SSH no conectado: {h}")),
        }
    }

    pub fn register_remote(
        &self,
        host: String,
        target: SshTarget,
        capyd_path: String,
        askpass: Arc<AskpassServer>,
        app: AppHandle,
    ) -> Result<Arc<DaemonClient>, String> {
        if let Some(prev) = lock(&self.remotes).remove(&host) {
            prev.close();
        }
        let client = DaemonClient::remote(
            host.clone(),
            target,
            capyd_path,
            askpass,
            app,
            self.agent_listener.clone(),
            self.agents.clone(),
        );
        client.ensure_connected()?;
        lock(&self.remotes).insert(host, client.clone());
        Ok(client)
    }

    pub fn disconnect(&self, host: &str) {
        if let Some(client) = lock(&self.remotes).remove(host) {
            client.close();
        }
    }

    pub fn listen_agents(&self, channel: Channel<Value>) {
        *lock(&self.agent_listener) = Some(channel);
    }

    pub fn set_agents(&self, agents: Vec<AgentSpec>) -> Result<(), String> {
        *lock(&self.agents) = Some(agents.clone());
        let res = self.local.send(ClientMsg::SetAgents { agents: agents.clone() });
        let remotes: Vec<Arc<DaemonClient>> = lock(&self.remotes).values().cloned().collect();
        for client in remotes {
            let _ = client.send(ClientMsg::SetAgents { agents: agents.clone() });
        }
        res
    }
}

fn request_id(msg: &DaemonMsg) -> Option<RequestId> {
    match msg {
        DaemonMsg::Spawned { req, .. }
        | DaemonMsg::Attached { req, .. }
        | DaemonMsg::Sessions { req, .. }
        | DaemonMsg::Frame { req, .. }
        | DaemonMsg::SelectionText { req, .. }
        | DaemonMsg::Cwd { req, .. }
        | DaemonMsg::SavedSession { req, .. }
        | DaemonMsg::ClearedRecovery { req, .. } => Some(*req),
        DaemonMsg::Error { req, .. } => *req,
        _ => None,
    }
}

fn connect_or_spawn(socket: &PathBuf) -> Result<UnixStream, String> {
    if let Ok(stream) = UnixStream::connect(socket) {
        return Ok(stream);
    }
    spawn_daemon(socket)?;
    let start = Instant::now();
    loop {
        match UnixStream::connect(socket) {
            Ok(stream) => return Ok(stream),
            Err(e) if start.elapsed() > CONNECT_TIMEOUT => return Err(format!("no se pudo conectar con capyd: {e}")),
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    }
}

pub fn daemon_binary() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("capyd")))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("capyd"))
}

fn spawn_daemon(socket: &PathBuf) -> Result<(), String> {
    let log_path = capy_core::state::state_dir().join("capyd.log");
    let _ = std::fs::create_dir_all(log_path.parent().unwrap_or(&log_path));
    let log = std::fs::OpenOptions::new().create(true).append(true).open(&log_path).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(daemon_binary());
    cmd.arg("--socket").arg(socket).stdin(Stdio::null()).stdout(Stdio::null()).stderr(log);
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = cmd.spawn().map_err(|e| format!("no se pudo iniciar capyd: {e}"))?;
    std::thread::Builder::new().name("capyd-reaper".into()).spawn(move || child.wait()).map_err(|e| e.to_string())?;
    Ok(())
}
