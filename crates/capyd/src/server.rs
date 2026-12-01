use std::collections::HashMap;
use std::io::{BufReader, BufWriter};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};


use capy_proto::{is_decode_error, read_msg, write_msg, AgentSpec, ClientMsg, DaemonMsg, RequestId, SelectKind, SessionId, PROTOCOL_VERSION};
use capy_term::SelectionKind;

use crate::agents;
use crate::session::{lock, Session};

pub type ClientId = u64;

/// Session whose visible state may change after handling `msg`, so pending output gets announced
/// without any polling thread.
fn session_of(msg: &ClientMsg) -> Option<SessionId> {
    match msg {
        ClientMsg::Attach { id, .. }
        | ClientMsg::Resize { id, .. }
        | ClientMsg::Scroll { id, .. }
        | ClientMsg::Frame { id, .. }
        | ClientMsg::SelectStart { id, .. }
        | ClientMsg::SelectUpdate { id, .. }
        | ClientMsg::SelectClear { id }
        | ClientMsg::Input { id, .. } => Some(*id),
        _ => None,
    }
}

/// Shared daemon state: sessions and the outbound queue of every connected client.
pub struct Hub {
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    clients: Mutex<HashMap<ClientId, Sender<DaemonMsg>>>,
    next_session: AtomicU64,
    next_client: AtomicU64,
    scrollback: usize,
    last_activity: Mutex<Instant>,
    agents: Mutex<Vec<AgentSpec>>,
}

impl Hub {
    pub fn new(scrollback: usize) -> Arc<Self> {
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Arc::new(Self {
            sessions: Mutex::new(HashMap::new()),
            clients: Mutex::new(HashMap::new()),
            next_session: AtomicU64::new((epoch & 0xffff_ffff) << 16),
            next_client: AtomicU64::new(1),
            scrollback,
            last_activity: Mutex::new(Instant::now()),
            agents: Mutex::new(agents::default_agents()),
        })
    }

    pub fn send_to(&self, clients: &[ClientId], msg: DaemonMsg) {
        let map = lock(&self.clients);
        for id in clients {
            if let Some(tx) = map.get(id) {
                let _ = tx.send(msg.clone());
            }
        }
    }

    /// Agent changes go to every client: the sidebar lists sessions the UI is not attached to.
    pub fn broadcast(&self, msg: DaemonMsg) {
        for tx in lock(&self.clients).values() {
            let _ = tx.send(msg.clone());
        }
    }

    /// Runs agent detection over the live sessions; called once per `agents::TICK`.
    pub fn tick_agents(&self) {
        let specs = lock(&self.agents).clone();
        let sessions: Vec<Arc<Session>> = lock(&self.sessions).values().cloned().collect();
        for session in sessions {
            session.agent_tick(&specs, self);
        }
    }

    pub fn is_idle_for(&self, duration: Duration) -> bool {
        let empty = lock(&self.sessions).is_empty() && lock(&self.clients).is_empty();
        empty && lock(&self.last_activity).elapsed() >= duration
    }

    fn touch(&self) {
        *lock(&self.last_activity) = Instant::now();
    }

    fn session(&self, id: SessionId) -> Result<Arc<Session>, String> {
        lock(&self.sessions).get(&id).cloned().ok_or_else(|| format!("unknown session {id}"))
    }

    pub fn serve(self: Arc<Self>, stream: UnixStream) {
        let client = self.next_client.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel::<DaemonMsg>();
        let Ok(write_half) = stream.try_clone() else { return };
        let writer = std::thread::spawn(move || {
            let mut out = BufWriter::new(write_half);
            for msg in rx {
                if write_msg(&mut out, &msg).is_err() {
                    break;
                }
            }
        });

        let mut input = BufReader::new(stream);
        if self.handshake(&mut input, &tx) {
            lock(&self.clients).insert(client, tx.clone());
            self.touch();
            loop {
                let msg = match read_msg::<_, ClientMsg>(&mut input) {
                    Ok(msg) => msg,
                    Err(e) if is_decode_error(&e) => {
                        let _ = tx.send(DaemonMsg::Error { req: None, message: format!("unsupported message: {e}") });
                        continue;
                    }
                    Err(_) => break,
                };
                self.touch();
                let target = session_of(&msg);
                if let Err((req, message)) = self.handle(client, msg, &tx) {
                    let _ = tx.send(DaemonMsg::Error { req, message });
                }
                if let Some(session) = target.and_then(|id| self.session(id).ok()) {
                    session.notify(&self);
                }
            }
        }

        lock(&self.clients).remove(&client);
        for session in lock(&self.sessions).values() {
            session.unsubscribe(client);
        }
        self.touch();
        drop(tx);
        let _ = writer.join();
    }

    fn handshake(&self, input: &mut BufReader<UnixStream>, tx: &Sender<DaemonMsg>) -> bool {
        match read_msg::<_, ClientMsg>(input) {
            Ok(ClientMsg::Hello { version, .. }) if version == PROTOCOL_VERSION => {
                let welcome = DaemonMsg::Welcome { version: PROTOCOL_VERSION, daemon_version: env!("CARGO_PKG_VERSION").into() };
                tx.send(welcome).is_ok()
            }
            Ok(ClientMsg::Hello { version, .. }) => {
                let message = format!("protocol mismatch: daemon {PROTOCOL_VERSION}, client {version}");
                let _ = tx.send(DaemonMsg::Error { req: None, message });
                false
            }
            _ => false,
        }
    }

    fn handle(self: &Arc<Self>, client: ClientId, msg: ClientMsg, tx: &Sender<DaemonMsg>) -> Result<(), (Option<RequestId>, String)> {
        let no_req = |e: String| (None, e);
        match msg {
            ClientMsg::Hello { .. } => {}
            ClientMsg::Spawn { req, spec } => {
                let id = self.next_session.fetch_add(1, Ordering::Relaxed);
                let session = Session::spawn(id, spec, self.scrollback, self.clone()).map_err(|e| (Some(req), e))?;
                session.subscribe(client);
                let info = session.info();
                lock(&self.sessions).insert(id, session);
                let _ = tx.send(DaemonMsg::Spawned { req, info });
            }
            ClientMsg::Attach { req, id } => {
                let session = self.session(id).map_err(|e| (Some(req), e))?;
                session.subscribe(client);
                let _ = tx.send(DaemonMsg::Attached { req, info: session.info() });
            }
            ClientMsg::Detach { id } => self.session(id).map_err(no_req)?.unsubscribe(client),
            ClientMsg::Input { id, bytes } => {
                self.session(id).map_err(no_req)?.input(&bytes).map_err(|e| (None, e.to_string()))?
            }
            ClientMsg::Resize { id, cols, rows } => self.session(id).map_err(no_req)?.resize(cols, rows).map_err(no_req)?,
            ClientMsg::Scroll { id, lines } => self.session(id).map_err(no_req)?.scroll(lines),
            ClientMsg::Frame { req, id, full } => {
                let bytes = self.session(id).map_err(|e| (Some(req), e))?.frame(full);
                let _ = tx.send(DaemonMsg::Frame { req, id, bytes });
            }
            ClientMsg::SelectStart { id, col, row, kind } => {
                let kind = match kind {
                    SelectKind::Simple => SelectionKind::Simple,
                    SelectKind::Word => SelectionKind::Word,
                    SelectKind::Line => SelectionKind::Line,
                };
                self.session(id).map_err(no_req)?.select_start(col, row, kind)
            }
            ClientMsg::SelectUpdate { id, col, row } => self.session(id).map_err(no_req)?.select_update(col, row),
            ClientMsg::SelectClear { id } => self.session(id).map_err(no_req)?.select_clear(),
            ClientMsg::SelectionText { req, id } => {
                let text = self.session(id).map_err(|e| (Some(req), e))?.selection_text();
                let _ = tx.send(DaemonMsg::SelectionText { req, text });
            }
            ClientMsg::List { req } => {
                let mut sessions: Vec<_> = lock(&self.sessions).values().map(|s| s.info()).collect();
                sessions.sort_by_key(|s| s.id);
                let _ = tx.send(DaemonMsg::Sessions { req, sessions });
            }
            ClientMsg::Cwd { req, id } => {
                let path = self.session(id).map_err(|e| (Some(req), e))?.cwd();
                let _ = tx.send(DaemonMsg::Cwd { req, path });
            }
            ClientMsg::SetAgents { agents } => *lock(&self.agents) = agents,
            ClientMsg::Kill { id } => {
                if let Some(session) = lock(&self.sessions).remove(&id) {
                    session.kill();
                }
            }
        }
        Ok(())
    }
}
