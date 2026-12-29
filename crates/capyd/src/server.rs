use std::collections::HashMap;
use std::io::{BufReader, BufWriter};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};


use capy_proto::{is_decode_error, read_msg, write_msg, ClientMsg, DaemonMsg, RequestId, SelectKind, SessionId, PROTOCOL_VERSION};
use capy_term::SelectionKind;

use crate::agents::{self, KnownAgent};
use crate::recovery::{RecoveryStore, SavedTerminalSession};
use crate::session::{disk_conflicts, lock, ConversationSlot, Session};

pub type ClientId = u64;

/// Session whose visible state may change after handling `msg`, so pending output gets announced
/// without any polling thread.
fn session_of(msg: &ClientMsg) -> Option<SessionId> {
    match msg {
        ClientMsg::Attach { id, .. }
        | ClientMsg::Detach { id }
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

/// Set from the SIGTERM/SIGINT/SIGHUP handler. Read directly so a terminal that ends in the same
/// instant as the daemon's own signal (an OS shutdown signals the whole session at once) is
/// already treated as part of the shutdown.
pub static SHUTDOWN_SIGNALED: AtomicBool = AtomicBool::new(false);

/// How long a terminal whose agent or shell ended keeps its recovery entry. An OS shutdown kills
/// agents and shells before (or while) capyd saves; forgetting them at once lost the
/// conversation IDs exactly when they were needed.
pub const FORGET_GRACE: Duration = Duration::from_secs(5);

/// What the live terminals with an agent know about their conversations.
fn conversation_slots(sessions: &[Arc<Session>]) -> Vec<ConversationSlot> {
    sessions.iter().filter(|s| s.is_alive()).map(|s| s.conversation_slot()).filter(|slot| slot.agent.is_some()).collect()
}

/// Shared daemon state: sessions and the outbound queue of every connected client.
pub struct Hub {
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    clients: Mutex<HashMap<ClientId, Sender<DaemonMsg>>>,
    next_session: AtomicU64,
    next_client: AtomicU64,
    scrollback: usize,
    last_activity: Mutex<Instant>,
    agents: Mutex<Vec<Arc<KnownAgent>>>,
    pub recovery: RecoveryStore,
    shutting_down: AtomicBool,
    scrollback_ticks: AtomicU64,
    /// Sessions whose agent or shell ended, with when: forgotten after [`FORGET_GRACE`].
    forget: Mutex<HashMap<SessionId, Instant>>,
}

impl Hub {
    pub fn new(scrollback: usize, recovery_dir: PathBuf) -> Arc<Self> {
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
            agents: Mutex::new(agents::known_agents(agents::default_agents())),
            recovery: RecoveryStore::new(recovery_dir),
            shutting_down: AtomicBool::new(false),
            scrollback_ticks: AtomicU64::new(0),
            forget: Mutex::new(HashMap::new()),
        })
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::Acquire) || SHUTDOWN_SIGNALED.load(Ordering::Acquire)
    }

    /// Schedules dropping the recovery entry of `id` (its agent or shell ended). Keeps the first
    /// time it was asked, so a gone agent is not postponed forever by later ticks.
    pub fn forget_later(&self, id: SessionId) {
        lock(&self.forget).entry(id).or_insert_with(Instant::now);
    }

    /// The agent is back (or a new one started): keep its entry.
    pub fn keep(&self, id: SessionId) {
        lock(&self.forget).remove(&id);
    }

    /// Forgets the entries whose grace ran out; never while shutting down.
    fn forget_expired(&self, now: Instant) {
        if self.is_shutting_down() {
            return;
        }
        let expired: Vec<SessionId> = {
            let mut pending = lock(&self.forget);
            let ids: Vec<SessionId> = pending.iter().filter(|(_, at)| now.duration_since(**at) >= FORGET_GRACE).map(|(id, _)| *id).collect();
            for id in &ids {
                pending.remove(id);
            }
            ids
        };
        for id in expired {
            if let Some(session) = lock(&self.sessions).get(&id).cloned() {
                session.reset_recovery();
            }
            self.recovery.remove_session(id);
        }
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

    /// Runs after every terminal was looked at, since two may deduce the same id in one round.
    fn reconcile_disk_ids(sessions: &[Arc<Session>]) {
        for (session_id, conversation_id) in disk_conflicts(&conversation_slots(sessions)) {
            if let Some(session) = sessions.iter().find(|s| s.id == session_id) {
                session.drop_disk_conversation(&conversation_id);
            }
        }
    }

    /// Runs agent detection over the live sessions; called once per `agents::TICK`.
    pub fn tick_agents(&self) {
        if self.is_shutting_down() {
            return;
        }
        let known = lock(&self.agents).clone();
        let sessions: Vec<Arc<Session>> = lock(&self.sessions).values().cloned().collect();
        let slots = conversation_slots(&sessions);
        for session in &sessions {
            session.agent_tick(&known, self, &slots);
        }
        Self::reconcile_disk_ids(&sessions);
        self.forget_expired(Instant::now());
        let active_agents: Vec<SavedTerminalSession> = sessions
            .iter()
            .filter(|s| s.has_active_agent())
            .filter_map(|s| s.recovery_snapshot())
            .collect();
        self.recovery.upsert_many(&active_agents);

        // Snapshot scrollback every 30s only for sessions that produced output since the last save.
        let tick = self.scrollback_ticks.fetch_add(1, Ordering::Relaxed) + 1;
        if tick % 30 == 0 {
            for session in &sessions {
                if session.info().alive {
                    if let Some(bytes) = session.serialize_scrollback_if_dirty() {
                        self.recovery.write_scrollback(session.id, &bytes);
                    }
                }
            }
        }
    }

    /// Graceful OS-shutdown handler: freezes cleanup, writes a baseline snapshot, sends Ctrl+C
    /// to active agents so they print their official resume command, saves the final snapshot,
    /// and terminates remaining children.
    pub fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::SeqCst) {
            return;
        }
        self.snapshot_all();
        let agent_sessions: Vec<Arc<Session>> = lock(&self.sessions)
            .values()
            .filter(|s| s.has_active_agent())
            .cloned()
            .collect();
        if !agent_sessions.is_empty() {
            for s in &agent_sessions {
                s.send_ctrl_c();
            }
            std::thread::sleep(Duration::from_millis(250));
            for s in &agent_sessions {
                if s.info().alive && !s.has_output_conversation_id() {
                    s.send_ctrl_c();
                }
            }
            let deadline = Instant::now() + Duration::from_millis(1_200);
            while Instant::now() < deadline {
                let done = agent_sessions
                    .iter()
                    .all(|s| !s.info().alive || s.has_output_conversation_id());
                if done {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            self.snapshot_all();
        }
        let remaining: Vec<Arc<Session>> = lock(&self.sessions).values().cloned().collect();
        for s in remaining {
            s.kill();
        }
    }

    fn snapshot_all(&self) {
        let sessions: Vec<Arc<Session>> = lock(&self.sessions).values().cloned().collect();
        Self::reconcile_disk_ids(&sessions);
        let mut meta = Vec::new();
        for s in &sessions {
            let bytes = s.serialize_scrollback();
            self.recovery.write_scrollback(s.id, &bytes);
            if let Some(snap) = s.recovery_snapshot() {
                if snap.agent.is_some() || !bytes.is_empty() {
                    meta.push(snap);
                }
            }
        }
        self.recovery.upsert_many(&meta);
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
        // Collected first: a fallback resize reflows the scrollback and must not block other clients' lookups.
        let sessions: Vec<Arc<Session>> = lock(&self.sessions).values().cloned().collect();
        for session in sessions {
            session.unsubscribe(client);
            session.notify(&self);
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
                let size = (spec.cols.max(2), spec.rows.max(2));
                let session = Session::spawn(id, spec, self.scrollback, self.clone()).map_err(|e| (Some(req), e))?;
                session.subscribe(client, Some(size));
                let info = session.info();
                lock(&self.sessions).insert(id, session);
                let _ = tx.send(DaemonMsg::Spawned { req, info });
            }
            ClientMsg::Attach { req, id } => {
                let session = self.session(id).map_err(|e| (Some(req), e))?;
                session.subscribe(client, None);
                let _ = tx.send(DaemonMsg::Attached { req, info: session.info() });
            }
            ClientMsg::Detach { id } => self.session(id).map_err(no_req)?.unsubscribe(client),
            ClientMsg::Input { id, bytes } => {
                self.session(id).map_err(no_req)?.input(client, &bytes).map_err(|e| (None, e.to_string()))?
            }
            ClientMsg::Resize { id, cols, rows } => self.session(id).map_err(no_req)?.resize(client, cols, rows).map_err(no_req)?,
            ClientMsg::Scroll { id, lines } => self.session(id).map_err(no_req)?.scroll(lines),
            ClientMsg::Frame { req, id, full } => {
                let bytes = self.session(id).map_err(|e| (Some(req), e))?.frame(client, full);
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
            ClientMsg::SetAgents { agents } => {
                let known = agents::known_agents(agents);
                *lock(&self.agents) = known;
            }
            ClientMsg::ExplainAgent { req, id } => {
                let report = self.session(id).map_err(|e| (Some(req), e))?.explain_agent();
                let _ = tx.send(DaemonMsg::AgentExplained { req, report });
            }
            ClientMsg::SavedSession { req, id } => {
                let session = self.recovery.get_session(id);
                let _ = tx.send(DaemonMsg::SavedSession { req, session });
            }
            ClientMsg::ClearSavedSession { id } => {
                self.recovery.remove_session(id);
            }
            ClientMsg::ClearRecovery { req } => {
                let count = self.recovery.clear_all();
                let _ = tx.send(DaemonMsg::ClearedRecovery { req, count });
            }
            ClientMsg::Kill { id } => {
                if let Some(session) = lock(&self.sessions).remove(&id) {
                    session.kill();
                    if !self.is_shutting_down() {
                        self.recovery.remove_session(id);
                    }
                }
            }
        }
        Ok(())
    }
}
