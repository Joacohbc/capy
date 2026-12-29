//! Connection pool from a UI transport (desktop or `capy-web`) to local and SSH-remote `capyd`
//! daemons: request/response, event routing, agent aggregation and fail2ban-safe auto-reconnect.
//! How a remote daemon is reached (ssh, askpass) belongs to the transport: see [`DaemonEndpoint`].

use std::collections::{HashMap, VecDeque};
use std::io::{BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use capy_core::ssh::{classify_ssh_failure, SshFailureKind};
use capy_proto::{read_msg, write_msg, AgentSpec, ClientMsg, DaemonMsg, RequestId, SessionId, PROTOCOL_VERSION};
use serde_json::{json, Value};

use crate::Channel;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct ActiveTransport {
    writer: Box<dyn Write + Send>,
    child: Option<Child>,
    /// The local socket, shut down on close: the reader thread holds a clone, so dropping the
    /// writer alone would leave the connection open.
    socket: Option<UnixStream>,
}

/// A fresh connection to a daemon. `child` is the bridge process (ssh) when there is one, and
/// `stderr` collects its error output to tell an authentication failure from the rest.
pub struct Transport {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    pub child: Option<Child>,
    pub stderr: Option<Arc<Mutex<String>>>,
}

/// How to reach a remote daemon and where to report its state. Only the desktop implements it
/// (ssh with its own askpass): the local daemon needs neither.
pub trait DaemonEndpoint: Send + Sync {
    fn host(&self) -> &str;
    fn connect(&self) -> Result<Transport, String>;
    /// `connected`, `reconnecting`, `error` or `auth_error`, with the ssh message when there is one.
    fn status(&self, status: &str, message: Option<&str>);
}

impl Drop for ActiveTransport {
    fn drop(&mut self) {
        if let Some(socket) = self.socket.take() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

enum Endpoint {
    Local { socket: PathBuf },
    Remote(Box<dyn DaemonEndpoint>),
}

const MAX_EARLY_EVENTS: usize = 64;
const MAX_EARLY_SESSIONS: usize = 64;

/// Session channels plus events that arrived before `listen` (for example the first `Dirty`
/// emitted between `Spawned` and the caller registering its listener).
#[derive(Default)]
struct ListenerState {
    channels: HashMap<SessionId, Channel>,
    early: HashMap<SessionId, Vec<Value>>,
    early_order: VecDeque<SessionId>,
}

pub struct DaemonClient {
    endpoint: Endpoint,
    out: Mutex<Option<ActiveTransport>>,
    /// Held while connecting, so callers racing on a fresh client share one connection instead
    /// of each opening one (and closing the other's).
    connecting: Mutex<()>,
    pending: Mutex<HashMap<RequestId, Sender<DaemonMsg>>>,
    listeners: Mutex<ListenerState>,
    next_req: AtomicU64,
    reconnecting: Mutex<bool>,
    closed: AtomicBool,
    /// Receives agent changes for every session, attached or not (agents sidebar).
    agent_listener: Arc<Mutex<Option<Channel>>>,
    /// Last agent list from agents.json, re-sent after reconnecting to a fresh daemon.
    agents: Arc<Mutex<Option<Vec<AgentSpec>>>>,
}

impl DaemonClient {
    pub fn local(socket: PathBuf, agent_listener: Arc<Mutex<Option<Channel>>>, agents: Arc<Mutex<Option<Vec<AgentSpec>>>>) -> Arc<Self> {
        Arc::new(Self {
            endpoint: Endpoint::Local { socket },
            out: Mutex::new(None),
            connecting: Mutex::new(()),
            pending: Mutex::new(HashMap::new()),
            listeners: Mutex::new(ListenerState::default()),
            next_req: AtomicU64::new(1),
            reconnecting: Mutex::new(false),
            closed: AtomicBool::new(false),
            agent_listener,
            agents,
        })
    }

    pub fn remote(endpoint: Box<dyn DaemonEndpoint>, agent_listener: Arc<Mutex<Option<Channel>>>, agents: Arc<Mutex<Option<Vec<AgentSpec>>>>) -> Arc<Self> {
        Arc::new(Self {
            endpoint: Endpoint::Remote(endpoint),
            out: Mutex::new(None),
            connecting: Mutex::new(()),
            pending: Mutex::new(HashMap::new()),
            listeners: Mutex::new(ListenerState::default()),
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
            Endpoint::Remote(endpoint) => Some(endpoint.host()),
        }
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        *lock(&self.out) = None;
        lock(&self.pending).clear();
        let mut listeners = lock(&self.listeners);
        listeners.early.clear();
        listeners.early_order.clear();
    }

    fn emit_remote_status(&self, status: &str, message: Option<&str>) {
        if let Endpoint::Remote(endpoint) = &self.endpoint {
            endpoint.status(status, message);
        }
    }

    pub fn ensure_connected(self: &Arc<Self>) -> Result<(), String> {
        if self.closed.load(Ordering::Acquire) {
            return Err("conexión cerrada".into());
        }
        if lock(&self.out).is_some() {
            return Ok(());
        }
        let _connecting = lock(&self.connecting);
        if lock(&self.out).is_some() {
            return Ok(());
        }
        let (mut reader, mut writer, child, stderr_buf, socket) = match &self.endpoint {
            Endpoint::Local { socket } => {
                let stream = connect_or_spawn(socket)?;
                let r: Box<dyn Read + Send> = Box::new(stream.try_clone().map_err(|e| e.to_string())?);
                let shutdown = stream.try_clone().map_err(|e| e.to_string())?;
                let w: Box<dyn Write + Send> = Box::new(stream);
                (BufReader::new(r), w, None, None, Some(shutdown))
            }
            Endpoint::Remote(endpoint) => {
                let t = endpoint.connect()?;
                (BufReader::new(t.reader), t.writer, t.child, t.stderr, None)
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
        *lock(&self.out) = Some(ActiveTransport { writer, child, socket });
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
        {
            let mut listeners = lock(&self.listeners);
            listeners.early.clear();
            listeners.early_order.clear();
        }
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        self.broadcast(json!({ "kind": "disconnected" }));
        self.emit_remote_status("reconnecting", None);
        self.spawn_reconnect();
    }

    fn dispatch(&self, msg: DaemonMsg) {
        let host = self.host_name();
        // Only Spawned/Attached open an early slot: unrelated Agent broadcasts or late events
        // after unlisten must not fill the bounded table and starve new sessions.
        if let DaemonMsg::Spawned { info, .. } | DaemonMsg::Attached { info, .. } = &msg {
            let id = info.id;
            let mut listeners = lock(&self.listeners);
            if !listeners.channels.contains_key(&id) && !listeners.early.contains_key(&id) {
                while listeners.early.len() >= MAX_EARLY_SESSIONS {
                    let Some(oldest) = listeners.early_order.pop_front() else { break };
                    listeners.early.remove(&oldest);
                }
                listeners.early.insert(id, Vec::new());
                listeners.early_order.push_back(id);
            }
        }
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
        let mut listeners = lock(&self.listeners);
        if let Some(channel) = listeners.channels.get(&session) {
            let _ = channel.send(event);
        } else if let Some(queue) = listeners.early.get_mut(&session) {
            if queue.len() < MAX_EARLY_EVENTS {
                queue.push(event);
            }
        }
    }

    fn broadcast(&self, event: Value) {
        for channel in lock(&self.listeners).channels.values() {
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
            let ids: Vec<SessionId> = lock(&self.listeners).channels.keys().copied().collect();
            for id in ids {
                let event = match self.request(|req| ClientMsg::Attach { req, id }) {
                    Ok(_) => json!({ "kind": "reconnected" }),
                    Err(_) => json!({ "kind": "gone" }),
                };
                if let Some(channel) = lock(&self.listeners).channels.get(&id) {
                    let _ = channel.send(event);
                }
            }
        });
    }

    pub fn listen(&self, id: SessionId, channel: Channel) {
        let mut listeners = lock(&self.listeners);
        listeners.channels.insert(id, channel);
        listeners.early_order.retain(|queued| *queued != id);
        if let Some(events) = listeners.early.remove(&id) {
            if let Some(channel) = listeners.channels.get(&id) {
                for event in events {
                    let _ = channel.send(event);
                }
            }
        }
    }

    pub fn unlisten(&self, id: SessionId) {
        let mut listeners = lock(&self.listeners);
        listeners.channels.remove(&id);
        listeners.early.remove(&id);
        listeners.early_order.retain(|queued| *queued != id);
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
    agent_listener: Arc<Mutex<Option<Channel>>>,
    agents: Arc<Mutex<Option<Vec<AgentSpec>>>>,
}

impl DaemonPool {
    pub fn new() -> Arc<Self> {
        Self::with_socket(capy_proto::default_socket_path())
    }

    /// A pool whose local daemon listens on `socket` (`capy-web --socket`, tests).
    pub fn with_socket(socket: PathBuf) -> Arc<Self> {
        let agent_listener = Arc::new(Mutex::new(None));
        let agents = Arc::new(Mutex::new(None));
        let local = DaemonClient::local(socket, agent_listener.clone(), agents.clone());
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

    pub fn register_remote(&self, endpoint: Box<dyn DaemonEndpoint>) -> Result<Arc<DaemonClient>, String> {
        let host = endpoint.host().to_owned();
        if let Some(prev) = lock(&self.remotes).remove(&host) {
            prev.close();
        }
        let client = DaemonClient::remote(endpoint, self.agent_listener.clone(), self.agents.clone());
        client.ensure_connected()?;
        lock(&self.remotes).insert(host, client.clone());
        Ok(client)
    }

    /// Closes every connection for good (a browser of `capy-web` left): each daemon sees its
    /// client go and forgets its sizes (D40).
    pub fn close(&self) {
        self.local.close();
        for (_, client) in lock(&self.remotes).drain() {
            client.close();
        }
    }

    pub fn disconnect(&self, host: &str) {
        if let Some(client) = lock(&self.remotes).remove(host) {
            client.close();
        }
    }

    pub fn listen_agents(&self, channel: Channel) {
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
        | DaemonMsg::ClearedRecovery { req, .. }
        | DaemonMsg::AgentExplained { req, .. } => Some(*req),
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
    // Sessions inherit capyd's environment: never the `capy-web` token.
    cmd.env_remove("CAPY_WEB_TOKEN");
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

#[cfg(test)]
mod tests {
    use super::*;
    use capy_proto::SessionInfo;

    fn session_info(id: SessionId) -> SessionInfo {
        SessionInfo {
            id,
            cwd: None,
            argv: Vec::new(),
            title: None,
            cols: 80,
            rows: 24,
            exit_code: None,
            alive: true,
            started_unix: 0,
            agent: None,
            agent_state: Default::default(),
        }
    }

    #[test]
    fn early_session_events_are_delivered_when_the_listener_registers() {
        let client = DaemonClient::local(PathBuf::from("/nonexistent/capyd.sock"), Arc::new(Mutex::new(None)), Arc::new(Mutex::new(None)));
        // The daemon can emit Dirty between Spawned/Attached and this side calling listen.
        client.dispatch(DaemonMsg::Spawned { req: 1, info: session_info(7) });
        client.dispatch(DaemonMsg::Dirty { id: 7 });
        client.dispatch(DaemonMsg::Title { id: 7, title: Some("listo".into()) });
        let (tx, rx) = mpsc::channel();
        client.listen(7, Channel::new(move |event| tx.send(event).is_ok()));
        assert_eq!(rx.try_recv().unwrap()["kind"], "dirty");
        assert_eq!(rx.try_recv().unwrap()["title"], "listo");
        client.dispatch(DaemonMsg::Bell { id: 7 });
        assert_eq!(rx.try_recv().unwrap()["kind"], "bell");
        assert!(rx.try_recv().is_err());
        client.unlisten(7);
        client.dispatch(DaemonMsg::Dirty { id: 7 });
        client.listen(8, Channel::new(|_| true));
        assert!(rx.try_recv().is_err(), "other sessions do not leak into the closed one");
    }

    #[test]
    fn unattached_agent_events_do_not_fill_early_slots_or_starve_new_sessions() {
        let client = DaemonClient::local(PathBuf::from("/nonexistent/capyd.sock"), Arc::new(Mutex::new(None)), Arc::new(Mutex::new(None)));
        for id in 0..(MAX_EARLY_SESSIONS as u64 * 2) {
            client.dispatch(DaemonMsg::Agent { id, agent: Some("codex".into()), state: Default::default() });
        }
        {
            let listeners = lock(&client.listeners);
            assert!(listeners.early.is_empty());
            assert!(listeners.early_order.is_empty());
        }
        let fresh = MAX_EARLY_SESSIONS as u64 + 100;
        client.dispatch(DaemonMsg::Spawned { req: 1, info: session_info(fresh) });
        client.dispatch(DaemonMsg::Dirty { id: fresh });
        let (tx, rx) = mpsc::channel();
        client.listen(fresh, Channel::new(move |event| tx.send(event).is_ok()));
        assert_eq!(rx.try_recv().unwrap()["kind"], "dirty");

        // Oldest sessions are evicted at the cap instead of starving new ones.
        for offset in 0..=MAX_EARLY_SESSIONS as u64 {
            client.dispatch(DaemonMsg::Spawned { req: 2 + offset, info: session_info(1000 + offset) });
        }
        let listeners = lock(&client.listeners);
        assert_eq!(listeners.early.len(), MAX_EARLY_SESSIONS);
        assert!(!listeners.early.contains_key(&1000));
        assert!(listeners.early.contains_key(&(1000 + MAX_EARLY_SESSIONS as u64)));
        assert_eq!(listeners.early_order.len(), MAX_EARLY_SESSIONS);
    }
}
