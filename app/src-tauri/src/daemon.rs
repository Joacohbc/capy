//! Connection from the UI process to `capyd`: request/response, event routing and auto-reconnect.

use std::collections::HashMap;
use std::io::BufReader;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use capy_proto::{read_msg, write_msg, AgentSpec, ClientMsg, DaemonMsg, RequestId, SessionId, PROTOCOL_VERSION};
use serde_json::{json, Value};
use tauri::ipc::Channel;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct DaemonClient {
    socket: PathBuf,
    out: Mutex<Option<UnixStream>>,
    pending: Mutex<HashMap<RequestId, Sender<DaemonMsg>>>,
    listeners: Mutex<HashMap<SessionId, Channel<Value>>>,
    next_req: AtomicU64,
    reconnecting: Mutex<bool>,
    /// Receives agent changes for every session, attached or not (agents sidebar).
    agent_listener: Mutex<Option<Channel<Value>>>,
    /// Last agent list from agents.json, re-sent after reconnecting to a fresh daemon.
    agents: Mutex<Option<Vec<AgentSpec>>>,
}

impl DaemonClient {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            socket: capy_proto::default_socket_path(),
            out: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            listeners: Mutex::new(HashMap::new()),
            next_req: AtomicU64::new(1),
            reconnecting: Mutex::new(false),
            agent_listener: Mutex::new(None),
            agents: Mutex::new(None),
        })
    }

    pub fn ensure_connected(self: &Arc<Self>) -> Result<(), String> {
        if lock(&self.out).is_some() {
            return Ok(());
        }
        let stream = connect_or_spawn(&self.socket)?;
        let mut input = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut out = stream;
        write_msg(&mut out, &ClientMsg::Hello { version: PROTOCOL_VERSION, client: "capy".into() }).map_err(|e| e.to_string())?;
        match read_msg::<_, DaemonMsg>(&mut input).map_err(|e| e.to_string())? {
            DaemonMsg::Welcome { .. } => {}
            DaemonMsg::Error { message, .. } if message.starts_with("protocol mismatch") => {
                return Err(format!("{message}. Un capyd de otra versión sigue corriendo: cierra sus terminales y ejecuta `pkill capyd`."))
            }
            DaemonMsg::Error { message, .. } => return Err(format!("daemon rejected connection: {message}")),
            other => return Err(format!("unexpected handshake reply: {other:?}")),
        }
        if let Some(agents) = lock(&self.agents).clone() {
            write_msg(&mut out, &ClientMsg::SetAgents { agents }).map_err(|e| e.to_string())?;
        }
        *lock(&self.out) = Some(out);
        let me = self.clone();
        std::thread::Builder::new()
            .name("capyd-reader".into())
            .spawn(move || me.read_loop(input))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn read_loop(self: Arc<Self>, mut input: BufReader<UnixStream>) {
        while let Ok(msg) = read_msg::<_, DaemonMsg>(&mut input) {
            self.dispatch(msg);
        }
        *lock(&self.out) = None;
        lock(&self.pending).clear();
        self.broadcast(json!({ "kind": "disconnected" }));
        self.spawn_reconnect();
    }

    fn dispatch(&self, msg: DaemonMsg) {
        let (session, event) = match &msg {
            DaemonMsg::Dirty { id } => (*id, json!({ "kind": "dirty" })),
            DaemonMsg::Exited { id, code } => (*id, json!({ "kind": "exited", "code": code })),
            DaemonMsg::Title { id, title } => (*id, json!({ "kind": "title", "title": title })),
            DaemonMsg::Bell { id } => (*id, json!({ "kind": "bell" })),
            DaemonMsg::Agent { id, agent, state } => {
                let event = json!({ "kind": "agent", "id": id, "agent": agent, "state": state });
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
            while self.ensure_connected().is_err() {
                std::thread::sleep(delay);
                delay = (delay * 2).min(Duration::from_secs(5));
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

    pub fn listen_agents(&self, channel: Channel<Value>) {
        *lock(&self.agent_listener) = Some(channel);
    }

    pub fn set_agents(self: &Arc<Self>, agents: Vec<AgentSpec>) -> Result<(), String> {
        *lock(&self.agents) = Some(agents.clone());
        self.send(ClientMsg::SetAgents { agents })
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
        let stream = out.as_mut().ok_or("daemon disconnected")?;
        write_msg(stream, &msg).map_err(|e| {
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
                Err("daemon did not answer in time".into())
            }
        }
    }
}

fn request_id(msg: &DaemonMsg) -> Option<RequestId> {
    match msg {
        DaemonMsg::Spawned { req, .. }
        | DaemonMsg::Attached { req, .. }
        | DaemonMsg::Sessions { req, .. }
        | DaemonMsg::Frame { req, .. }
        | DaemonMsg::SelectionText { req, .. }
        | DaemonMsg::Cwd { req, .. } => Some(*req),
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
            Err(e) if start.elapsed() > CONNECT_TIMEOUT => return Err(format!("cannot reach capyd: {e}")),
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    }
}

fn daemon_binary() -> PathBuf {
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
    let mut child = cmd.spawn().map_err(|e| format!("cannot start capyd: {e}"))?;
    // Reap the daemon if it exits while the UI lives (idle exit, lost race to another daemon);
    // otherwise every exit leaves a zombie. If the UI exits first, init adopts the daemon.
    std::thread::Builder::new().name("capyd-reaper".into()).spawn(move || child.wait()).map_err(|e| e.to_string())?;
    Ok(())
}
