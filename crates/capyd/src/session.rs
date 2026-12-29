use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use capy_agents::{custom_config_dir, find_conversation, is_inherited_agent_marker, Conversation, Source};
use capy_proto::{AgentReport, DaemonMsg, SessionId, SessionInfo, SpawnSpec};

use crate::agents::{self, KnownAgent, Tracker};
use crate::recovery::{self, SavedTerminalSession};
use capy_term::{SelectionKind, Size, TermEvent, Terminal};
use portable_pty::{native_pty_system, Child, ChildKiller, CommandBuilder, MasterPty, PtySize};

use crate::server::{ClientId, Hub};

const READ_BUFFER_BYTES: usize = 64 * 1024;

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What each attached client needs so several can watch one session (D40): the size each one
/// last asked for, who owns the PTY size (the latest client to interact, like tmux's
/// `window-size latest`), and who read the last frame (the damage it consumed is gone for the rest).
#[derive(Default)]
struct Viewers {
    sizes: HashMap<ClientId, (u16, u16)>,
    active: Option<ClientId>,
    last_reader: Option<ClientId>,
}

impl Viewers {
    /// The size the PTY must take after `client` becomes active, if it differs from `current`.
    fn activate(&mut self, client: ClientId, current: (u16, u16)) -> Option<(u16, u16)> {
        self.active = Some(client);
        self.sizes.get(&client).copied().filter(|&size| size != current)
    }

    /// Remembers `client`'s size; returns it when that client owns the PTY size.
    fn request(&mut self, client: ClientId, size: (u16, u16)) -> Option<(u16, u16)> {
        self.sizes.insert(client, size);
        // An attach without a size yet must not freeze everyone else's resizes.
        if self.active.is_none_or(|active| !self.sizes.contains_key(&active)) {
            self.active = Some(client);
        }
        (self.active == Some(client)).then_some(size)
    }

    /// Forgets `client`; when it owned the size, another remaining client with a known size takes over.
    fn leave(&mut self, client: ClientId, remaining: &HashSet<ClientId>) -> Option<(u16, u16)> {
        self.sizes.remove(&client);
        if self.last_reader == Some(client) {
            self.last_reader = None;
        }
        if self.active != Some(client) {
            return None;
        }
        let next = remaining.iter().filter_map(|c| self.sizes.get(c).map(|&s| (*c, s))).min_by_key(|(c, _)| *c);
        self.active = next.map(|(c, _)| c);
        next.map(|(_, s)| s)
    }

    /// A delta is only valid for the client that read the previous frame while nobody else watches.
    fn needs_full(&mut self, client: ClientId, watchers: usize) -> bool {
        let full = watchers > 1 || self.last_reader != Some(client);
        self.last_reader = Some(client);
        full
    }
}

#[derive(Default)]
struct AgentRecovery {
    agent: Option<String>,
    started_unix: u64,
    conversation_id: Option<String>,
    source: Option<Source>,
    config_dir: Option<PathBuf>,
    /// Folder of the agent's process at the last lookup.
    cwd: Option<PathBuf>,
    /// Pid and start time of the agent this entry is about.
    process: Option<(i32, Option<String>)>,
    last_lookup: Option<Instant>,
}

impl AgentRecovery {
    fn of(agent: &str, pid: i32) -> Self {
        Self { agent: Some(agent.into()), started_unix: recovery::now_unix(), process: Some((pid, None)), ..Self::default() }
    }

    fn is_about(&self, agent: &str, pid: i32) -> bool {
        self.agent.as_deref() == Some(agent) && self.process.as_ref().is_some_and(|(known, _)| *known == pid)
    }

    /// Every second at first; an agent whose id cannot be found is not worth that forever.
    fn lookup_interval(&self) -> Duration {
        if self.conversation_id.is_some() {
            return Duration::from_secs(10);
        }
        let new = recovery::now_unix().saturating_sub(self.started_unix) < 30;
        Duration::from_secs(if new { 1 } else { 5 })
    }

    fn conversation(&self) -> Option<KnownConversation> {
        let id = self.conversation_id.clone()?;
        self.source.map(|source| KnownConversation { id, source })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KnownConversation {
    pub(crate) id: String,
    pub(crate) source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConversationSlot {
    pub(crate) session_id: SessionId,
    pub(crate) agent: Option<String>,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) conversation: Option<KnownConversation>,
}

/// The conversation to keep after a lookup. The registry and open files replace what was known;
/// arguments fill a gap or a deduction. A deduction from disk (`Source::Disk`) is accepted only
/// when no other live terminal runs the same agent in the same folder (`rival`) nor has that id,
/// and is dropped once the disk no longer supports it. What the agent printed on exit always stays.
pub(crate) fn decide_conversation(
    current: Option<KnownConversation>,
    found: Option<&Conversation>,
    rival: bool,
    taken: bool,
) -> Option<KnownConversation> {
    let deduced = current.as_ref().is_none_or(|known| known.source == Source::Disk);
    let accept = match (found.map(|f| f.source), current.as_ref().map(|c| c.source)) {
        (_, Some(Source::Output)) => false,
        (Some(Source::Registry | Source::OpenFile | Source::Output), _) => true,
        (Some(Source::Arguments), _) => deduced,
        (Some(Source::Disk), _) => deduced && !rival && !taken,
        (None, _) => deduced && !rival,
    };
    if !accept {
        return current;
    }
    found.map(|f| KnownConversation { id: f.id.clone(), source: f.source })
}

/// Disk ids to drop because another live terminal has the same one: nothing says whose it is.
pub(crate) fn disk_conflicts(slots: &[ConversationSlot]) -> Vec<(SessionId, String)> {
    let mut owners: HashMap<&str, usize> = HashMap::new();
    for conversation in slots.iter().filter_map(|slot| slot.conversation.as_ref()) {
        *owners.entry(conversation.id.as_str()).or_default() += 1;
    }
    slots
        .iter()
        .filter_map(|slot| slot.conversation.as_ref().map(|conversation| (slot.session_id, conversation)))
        .filter(|(_, conversation)| conversation.source == Source::Disk && owners[conversation.id.as_str()] > 1)
        .map(|(session_id, conversation)| (session_id, conversation.id.clone()))
        .collect()
}

/// The last look at the screen for an agent, valid while nothing it depends on changes.
struct Look {
    known: Arc<KnownAgent>,
    title: Option<String>,
    output_seq: u64,
    reading: agents::Reading,
    rule: Option<String>,
}

pub struct Session {
    pub id: SessionId,
    pid: Option<u32>,
    info: Mutex<SessionInfo>,
    term: Mutex<Terminal>,
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    dirty: AtomicBool,
    scrollback_dirty: AtomicBool,
    notified: AtomicBool,
    output_seq: AtomicU64,
    subscribers: Mutex<HashSet<ClientId>>,
    viewers: Mutex<Viewers>,
    tracker: Mutex<Tracker>,
    last_look: Mutex<Option<Look>>,
    recovery: Mutex<AgentRecovery>,
}

impl Session {
    pub fn spawn(id: SessionId, spec: SpawnSpec, scrollback: usize, hub: Arc<Hub>) -> Result<Arc<Self>, String> {
        let size = PtySize { rows: spec.rows.max(2), cols: spec.cols.max(2), pixel_width: 0, pixel_height: 0 };
        let pty = native_pty_system().openpty(size).map_err(|e| format!("openpty: {e}"))?;

        let mut cmd = match spec.argv.split_first() {
            Some((program, args)) => {
                let mut c = CommandBuilder::new(program);
                c.args(args);
                c
            }
            None => CommandBuilder::new_default_prog(),
        };
        // capy may be launched from inside an agent session; its markers must not leak into the
        // shells, or agents started there believe they are sub-sessions (e.g. Claude Code turns off
        // transcript saving).
        for (key, _) in std::env::vars_os() {
            if key.to_str().is_some_and(is_inherited_agent_marker) {
                cmd.env_remove(&key);
            }
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "capy");
        cmd.env("CAPY_SESSION_ID", id.to_string());
        let mut restore_from: Option<SessionId> = None;
        for (k, v) in &spec.env {
            if k == recovery::RESTORE_ENV_KEY {
                restore_from = v.parse::<u64>().ok();
                continue;
            }
            cmd.env(k, v);
        }
        let cwd = spec.cwd.clone().filter(|p| p.is_dir()).or_else(|| std::env::var_os("HOME").map(Into::into));
        if let Some(cwd) = &cwd {
            cmd.cwd(cwd);
        }

        let child = pty.slave.spawn_command(cmd).map_err(|e| format!("spawn: {e}"))?;
        let pid = child.process_id();
        drop(pty.slave);
        let reader = pty.master.try_clone_reader().map_err(|e| format!("reader: {e}"))?;
        let writer = pty.master.take_writer().map_err(|e| format!("writer: {e}"))?;

        let info = SessionInfo {
            id,
            cwd,
            argv: spec.argv,
            title: None,
            cols: size.cols,
            rows: size.rows,
            exit_code: None,
            alive: true,
            started_unix: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            agent: None,
            agent_state: Default::default(),
        };
        let mut term = Terminal::new(Size { cols: size.cols, rows: size.rows }, scrollback);
        if let Some(old_id) = restore_from {
            if let Some(saved) = hub.recovery.take_scrollback(old_id) {
                term.feed(&saved);
                term.feed(recovery::RESTORE_BANNER);
                let _ = term.take_events();
            }
        }
        let session = Arc::new(Session {
            id,
            pid,
            info: Mutex::new(info),
            term: Mutex::new(term),
            writer: Mutex::new(writer),
            master: Mutex::new(pty.master),
            killer: Mutex::new(child.clone_killer()),
            dirty: AtomicBool::new(true),
            scrollback_dirty: AtomicBool::new(false),
            notified: AtomicBool::new(false),
            output_seq: AtomicU64::new(0),
            subscribers: Mutex::new(HashSet::new()),
            viewers: Mutex::new(Viewers::default()),
            tracker: Mutex::new(Tracker::default()),
            last_look: Mutex::new(None),
            recovery: Mutex::new(AgentRecovery::default()),
        });

        let worker = session.clone();
        std::thread::Builder::new()
            .name(format!("pty-{id}"))
            .spawn(move || worker.pump(reader, child, hub))
            .map_err(|e| format!("thread: {e}"))?;
        Ok(session)
    }

    fn pump(self: Arc<Self>, mut reader: Box<dyn Read + Send>, mut child: Box<dyn Child + Send + Sync>, hub: Arc<Hub>) {
        let mut buf = vec![0u8; READ_BUFFER_BYTES];
        let outcome = catch_unwind(AssertUnwindSafe(|| loop {
            let n = match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let events = {
                let mut term = lock(&self.term);
                term.feed(&buf[..n]);
                term.take_events()
            };
            self.output_seq.fetch_add(1, Ordering::Release);
            self.dirty.store(true, Ordering::Release);
            self.scrollback_dirty.store(true, Ordering::Release);
            {
                let mut tracker = lock(&self.tracker);
                tracker.on_output(Instant::now());
                if agents::has_notification(&buf[..n]) {
                    tracker.on_signal();
                }
            }
            if hub.is_shutting_down() {
                self.scan_output_for_resume(&buf[..n]);
            }
            self.handle_events(events, &hub);
            self.notify(&hub);
        }));
        if outcome.is_err() {
            eprintln!("capyd: session {} panicked while parsing output", self.id);
            let _ = lock(&self.killer).kill();
        }

        let code = child.wait().ok().map(|s| s.exit_code() as i32);
        {
            let mut info = lock(&self.info);
            info.alive = false;
            info.exit_code = code;
        }
        self.dirty.store(true, Ordering::Release);
        if lock(&self.tracker).on_exit() {
            self.publish_agent(&hub);
        }
        // Not forgotten at once: in an OS shutdown the shell dies before capyd saves.
        if !hub.is_shutting_down() {
            hub.forget_later(self.id);
        }
        hub.send_to(&self.subscribers(), DaemonMsg::Exited { id: self.id, code });
    }

    fn handle_events(&self, events: Vec<TermEvent>, hub: &Hub) {
        for event in events {
            match event {
                TermEvent::Reply(bytes) => {
                    let _ = lock(&self.writer).write_all(&bytes);
                }
                TermEvent::Title(title) => {
                    lock(&self.info).title = title.clone();
                    hub.send_to(&self.subscribers(), DaemonMsg::Title { id: self.id, title });
                }
                TermEvent::Bell => {
                    lock(&self.tracker).on_signal();
                    hub.send_to(&self.subscribers(), DaemonMsg::Bell { id: self.id })
                }
            }
        }
    }

    /// Re-evaluates which agent runs in the foreground and its state; announces changes.
    pub fn agent_tick(&self, known: &[Arc<KnownAgent>], hub: &Hub, slots: &[ConversationSlot]) {
        let now = Instant::now();
        let (alive, title) = {
            let info = lock(&self.info);
            (info.alive, info.title.clone())
        };
        if !alive {
            return;
        }
        let pgid = lock(&self.master).process_group_leader();
        // The root process counts too: an agent resumed directly or exec'd by `sh -c` is the
        // session's own process, and a plain shell never matches an agent anyway.
        let foreground = pgid.and_then(agents::foreground_names);
        let agent = foreground.as_deref().and_then(|names| agents::identify(names, known));
        let reading = self.read_agent(agent, title);
        let spec = agent.map(|a| &a.spec);
        let changed = lock(&self.tracker).tick(now, spec.map(|s| s.name.as_str()), reading);
        if changed {
            self.publish_agent(hub);
        }
        if let (Some(s), Some(pgid)) = (spec, pgid) {
            hub.keep(self.id);
            let due = {
                let mut rec = lock(&self.recovery);
                if !rec.is_about(&s.name, pgid) {
                    *rec = AgentRecovery::of(&s.name, pgid);
                }
                rec.last_lookup.is_none_or(|last| now.duration_since(last) >= rec.lookup_interval())
            };
            if due {
                self.look_up_conversation(&s.name, pgid, slots);
            }
        } else if !hub.is_shutting_down() && lock(&self.recovery).agent.is_some() {
            hub.forget_later(self.id);
        }
    }

    fn look_up_conversation(&self, agent: &str, pid: i32, slots: &[ConversationSlot]) {
        let started = lock(&self.recovery).started_unix;
        let Some(process) = recovery::read_agent_process(agent, pid, started) else { return };
        let found = find_conversation(agent, &process);
        let mut others = slots.iter().filter(|slot| slot.session_id != self.id);
        let rival = others.clone().any(|slot| slot.agent.as_deref() == Some(agent) && slot.cwd == process.cwd);
        let taken = found.as_ref().is_some_and(|f| others.any(|slot| slot.conversation.as_ref().is_some_and(|c| c.id == f.id)));

        let mut rec = lock(&self.recovery);
        if !rec.is_about(agent, pid) {
            return;
        }
        let replaced = matches!(&rec.process, Some((_, Some(start))) if Some(start) != process.start_time.as_ref());
        if replaced {
            *rec = AgentRecovery::of(agent, pid);
            return;
        }
        let next = decide_conversation(rec.conversation(), found.as_ref(), rival, taken);
        rec.source = next.as_ref().map(|known| known.source);
        rec.conversation_id = next.map(|known| known.id);
        rec.config_dir = custom_config_dir(agent, &process);
        rec.process = Some((pid, process.start_time));
        rec.cwd = process.cwd;
        rec.last_lookup = Some(Instant::now());
    }

    /// Looks at the screen again only when there was output, a new title or another agent.
    fn read_agent(&self, known: Option<&Arc<KnownAgent>>, title: Option<String>) -> agents::Reading {
        let Some(known) = known else {
            *lock(&self.last_look) = None;
            return agents::Reading::Unknown { prompt_visible: false };
        };
        let output_seq = self.output_seq.load(Ordering::Acquire);
        if let Some(look) = lock(&self.last_look).as_ref() {
            if Arc::ptr_eq(&look.known, known) && look.output_seq == output_seq && look.title == title {
                return look.reading;
            }
        }
        let screen = lock(&self.term).screen_text();
        let (reading, rule) = known.read_screen(title.as_deref().unwrap_or(""), &screen);
        *lock(&self.last_look) = Some(Look { known: known.clone(), title, output_seq, reading, rule });
        reading
    }

    pub fn explain_agent(&self) -> Option<AgentReport> {
        let (rule, rules_version) = {
            let look = lock(&self.last_look);
            let look = look.as_ref()?;
            (look.rule.clone(), look.known.spec.rules_version.clone())
        };
        let (agent, state) = {
            let tracker = lock(&self.tracker);
            (tracker.agent.clone()?, tracker.state)
        };
        let conversation_source = {
            let recovery = lock(&self.recovery);
            recovery
                .conversation_id
                .as_ref()
                .and_then(|_| recovery.source)
                .map(|source| source.as_str().to_string())
        };
        Some(AgentReport { agent, state, rule, rules_version, conversation_source })
    }

    /// Drops the agent and conversation remembered for this terminal (see `Hub::forget_later`).
    pub fn reset_recovery(&self) {
        *lock(&self.recovery) = AgentRecovery::default();
    }

    fn scan_output_for_resume(&self, bytes: &[u8]) {
        // Fast pre-check so bulk terminal output stays zero-allocation unless a resume hint appears.
        let has_hint = bytes.windows(6).any(|w| {
            matches!(w, b"resume" | b"conver" | b"sessio" | b"openco" | b"claude" | b"codex ")
        }) || bytes.windows(4).any(|w| w == b"agy ");
        if !has_hint {
            return;
        }
        let cleaned = recovery::strip_ansi(bytes);
        if let Some((agent, id)) = recovery::extract_resume_from_output(&cleaned) {
            let mut rec = lock(&self.recovery);
            if rec.agent.as_deref().is_some_and(|cur| cur != agent) {
                return;
            }
            rec.agent = Some(agent);
            rec.conversation_id = Some(id);
            rec.source = Some(Source::Output);
        }
    }

    pub fn serialize_scrollback_if_dirty(&self) -> Option<Vec<u8>> {
        if !self.scrollback_dirty.swap(false, Ordering::AcqRel) {
            return None;
        }
        Some(self.serialize_scrollback())
    }

    pub fn has_active_agent(&self) -> bool {
        lock(&self.info).alive && lock(&self.recovery).agent.is_some()
    }

    pub fn has_output_conversation_id(&self) -> bool {
        let recovery = lock(&self.recovery);
        recovery.conversation_id.is_some() && recovery.source == Some(Source::Output)
    }

    pub fn is_alive(&self) -> bool {
        lock(&self.info).alive
    }

    pub(crate) fn conversation_slot(&self) -> ConversationSlot {
        let recovery = lock(&self.recovery);
        ConversationSlot {
            session_id: self.id,
            agent: recovery.agent.clone(),
            cwd: recovery.cwd.clone(),
            conversation: recovery.conversation(),
        }
    }

    pub(crate) fn drop_disk_conversation(&self, id: &str) {
        let mut recovery = lock(&self.recovery);
        if recovery.source == Some(Source::Disk) && recovery.conversation_id.as_deref() == Some(id) {
            recovery.conversation_id = None;
            recovery.source = None;
            recovery.last_lookup = Some(Instant::now());
        }
    }

    pub fn recovery_snapshot(&self) -> Option<SavedTerminalSession> {
        let rec = lock(&self.recovery);
        let agent = rec.agent.clone();
        let conversation_id = rec.conversation_id.clone();
        let config_dir = rec.config_dir.clone();
        drop(rec);
        Some(SavedTerminalSession {
            session_id: self.id,
            cwd: self.cwd(),
            agent,
            conversation_id,
            config_dir,
            saved_unix: recovery::now_unix(),
        })
    }

    pub fn serialize_scrollback(&self) -> Vec<u8> {
        lock(&self.term).serialize_ansi(recovery::MAX_RESTORE_LINES, recovery::MAX_RESTORE_BYTES)
    }

    pub fn send_ctrl_c(&self) {
        if lock(&self.info).alive {
            let _ = lock(&self.writer).write_all(b"\x03");
        }
    }

    fn publish_agent(&self, hub: &Hub) {
        let (agent, state) = {
            let tracker = lock(&self.tracker);
            (tracker.agent.clone(), tracker.state)
        };
        {
            let mut info = lock(&self.info);
            info.agent = agent.clone();
            info.agent_state = state;
        }
        hub.broadcast(DaemonMsg::Agent { id: self.id, agent, state });
    }

    pub fn info(&self) -> SessionInfo {
        lock(&self.info).clone()
    }

    pub fn subscribers(&self) -> Vec<ClientId> {
        lock(&self.subscribers).iter().copied().collect()
    }

    /// `size` is the one the client spawned with; an attach brings none until its first `Resize`.
    pub fn subscribe(&self, client: ClientId, size: Option<(u16, u16)>) {
        lock(&self.subscribers).insert(client);
        {
            let mut viewers = lock(&self.viewers);
            if let Some(size) = size {
                viewers.sizes.insert(client, size);
            }
            if let Some((cols, rows)) = viewers.activate(client, self.size()) {
                let _ = self.apply_size(cols, rows);
            }
        }
        self.notified.store(false, Ordering::Release);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn unsubscribe(&self, client: ClientId) {
        let remaining = {
            let mut subscribers = lock(&self.subscribers);
            subscribers.remove(&client);
            subscribers.clone()
        };
        let mut viewers = lock(&self.viewers);
        if let Some((cols, rows)) = viewers.leave(client, &remaining) {
            let _ = self.apply_size(cols, rows);
        }
    }

    fn size(&self) -> (u16, u16) {
        let info = lock(&self.info);
        (info.cols, info.rows)
    }

    /// Sends `Dirty` right away unless one is already outstanding, so latency stays minimal
    /// while a flood still produces at most one notification per frame the client pulls.
    pub fn notify(&self, hub: &Hub) {
        let subscribers = self.subscribers();
        if !subscribers.is_empty() && self.claim_notification() {
            hub.send_to(&subscribers, DaemonMsg::Dirty { id: self.id });
        }
    }

    /// Returns true once per batch of output so the hub can send a single `Dirty`.
    pub fn claim_notification(&self) -> bool {
        self.dirty.load(Ordering::Acquire) && !self.notified.swap(true, Ordering::AcqRel)
    }

    pub fn input(&self, client: ClientId, bytes: &[u8]) -> std::io::Result<()> {
        {
            let mut viewers = lock(&self.viewers);
            if let Some((cols, rows)) = viewers.activate(client, self.size()) {
                let _ = self.apply_size(cols, rows);
            }
        }
        lock(&self.tracker).on_input(Instant::now());
        {
            let mut term = lock(&self.term);
            term.scroll_to_bottom();
        }
        self.dirty.store(true, Ordering::Release);
        lock(&self.writer).write_all(bytes)
    }

    /// Applies the size only when `client` owns it; otherwise it is kept for when it does.
    pub fn resize(&self, client: ClientId, cols: u16, rows: u16) -> Result<(), String> {
        let size = (cols.max(2), rows.max(2));
        let mut viewers = lock(&self.viewers);
        match viewers.request(client, size) {
            Some((cols, rows)) => self.apply_size(cols, rows),
            None => Ok(()),
        }
    }

    /// Called with `viewers` held, so ownership and the PTY size change in the same order.
    /// Lock order: `viewers` → `info` / `master` / `term`; nothing takes `viewers` after those.
    fn apply_size(&self, cols: u16, rows: u16) -> Result<(), String> {
        let (cols, rows) = (cols.max(2), rows.max(2));
        lock(&self.master)
            .resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|e| e.to_string())?;
        lock(&self.term).resize(Size { cols, rows });
        let mut info = lock(&self.info);
        info.cols = cols;
        info.rows = rows;
        self.dirty.store(true, Ordering::Release);
        Ok(())
    }

    pub fn scroll(&self, lines: i32) {
        lock(&self.term).scroll(lines);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn select_start(&self, col: u16, row: u16, kind: SelectionKind) {
        lock(&self.term).select_start(col, row, kind);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn select_update(&self, col: u16, row: u16) {
        lock(&self.term).select_update(col, row);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn select_clear(&self) {
        lock(&self.term).select_clear();
        self.dirty.store(true, Ordering::Release);
    }

    pub fn selection_text(&self) -> Option<String> {
        lock(&self.term).selection_text()
    }

    pub fn frame(&self, client: ClientId, full: bool) -> Vec<u8> {
        let watchers = lock(&self.subscribers).len();
        let full = lock(&self.viewers).needs_full(client, watchers) || full;
        let bytes = {
            let mut term = lock(&self.term);
            self.dirty.store(false, Ordering::Release);
            term.take_frame(full)
        };
        self.notified.store(false, Ordering::Release);
        bytes
    }

    /// The shell's live working directory (follows `cd`), falling back to the spawn directory.
    pub fn cwd(&self) -> Option<std::path::PathBuf> {
        let live = self.pid.and_then(|pid| std::fs::read_link(format!("/proc/{pid}/cwd")).ok());
        live.or_else(|| lock(&self.info).cwd.clone())
    }

    pub fn kill(&self) {
        if lock(&self.info).alive {
            let _ = lock(&self.killer).kill();
        }
    }
}

#[cfg(test)]
mod viewers_tests {
    use super::Viewers;
    use std::collections::HashSet;

    #[test]
    fn a_single_reader_keeps_incremental_frames() {
        let mut v = Viewers::default();
        assert!(v.needs_full(1, 1), "first read of a client is full");
        assert!(!v.needs_full(1, 1));
        assert!(!v.needs_full(1, 1));
    }

    #[test]
    fn several_watchers_or_a_new_reader_get_full_frames() {
        let mut v = Viewers::default();
        v.needs_full(1, 1);
        assert!(v.needs_full(1, 2));
        assert!(v.needs_full(2, 1), "client 1 consumed the damage last");
    }

    #[test]
    fn only_the_active_client_sets_the_size() {
        let mut v = Viewers::default();
        assert_eq!(v.request(1, (80, 24)), Some((80, 24)));
        assert_eq!(v.request(2, (120, 40)), None);
        assert_eq!(v.activate(2, (80, 24)), Some((120, 40)));
        assert_eq!(v.activate(2, (120, 40)), None, "no resize when the size already matches");
    }

    #[test]
    fn an_active_client_without_a_size_yields_to_one_that_has_it() {
        let mut v = Viewers::default();
        v.request(1, (80, 24));
        assert_eq!(v.activate(2, (80, 24)), None, "attached without a size");
        assert_eq!(v.request(1, (90, 30)), Some((90, 30)));
        assert_eq!(v.active, Some(1));
    }

    #[test]
    fn the_size_falls_back_to_a_remaining_client() {
        let mut v = Viewers::default();
        v.request(1, (80, 24));
        v.request(2, (120, 40));
        v.activate(2, (80, 24));
        assert_eq!(v.leave(2, &HashSet::from([1])), Some((80, 24)));
        assert_eq!(v.active, Some(1));
        assert_eq!(v.leave(3, &HashSet::from([1])), None, "a client that never owned the size changes nothing");
    }
}

#[cfg(test)]
mod conversation_tests {
    use super::*;

    fn found(id: &str, source: Source) -> Conversation {
        Conversation { id: id.into(), source }
    }

    fn known(id: &str, source: Source) -> KnownConversation {
        KnownConversation { id: id.into(), source }
    }

    #[test]
    fn better_sources_replace_and_weaker_sources_only_fill_a_gap() {
        let old = || Some(known("old", Source::Arguments));
        let decide = |current, source| decide_conversation(current, Some(&found("new", source)), false, false);
        assert_eq!(decide(old(), Source::Registry), Some(known("new", Source::Registry)));
        assert_eq!(decide(old(), Source::OpenFile), Some(known("new", Source::OpenFile)));
        assert_eq!(decide(old(), Source::Arguments), old());
        assert_eq!(decide(old(), Source::Disk), old());
        assert_eq!(decide(None, Source::Disk), Some(known("new", Source::Disk)));
        assert_eq!(decide(Some(known("old", Source::Disk)), Source::Arguments), Some(known("new", Source::Arguments)));
        assert_eq!(decide(Some(known("out", Source::Output)), Source::Registry), Some(known("out", Source::Output)));
        assert_eq!(decide_conversation(old(), None, false, false), old());
    }

    #[test]
    fn a_deduction_needs_no_doubt_and_does_not_outlive_its_reason() {
        let disk = || Some(known("disk", Source::Disk));
        let again = found("disk", Source::Disk);
        assert_eq!(decide_conversation(None, Some(&again), true, false), None);
        assert_eq!(decide_conversation(None, Some(&again), false, true), None);
        assert_eq!(decide_conversation(disk(), None, false, false), None, "now there are several candidates");
        assert_eq!(decide_conversation(disk(), None, true, false), disk(), "the doubt is about the new neighbour");
        assert_eq!(decide_conversation(disk(), Some(&again), true, true), disk());
    }

    #[test]
    fn a_deduced_id_that_another_terminal_has_is_dropped() {
        let slot = |session_id, id, source| ConversationSlot { session_id, agent: None, cwd: None, conversation: Some(known(id, source)) };
        assert_eq!(disk_conflicts(&[slot(1, "same", Source::Disk), slot(2, "same", Source::Registry)]), [(1, "same".into())]);
        assert_eq!(disk_conflicts(&[slot(1, "same", Source::Disk), slot(2, "same", Source::Disk)]), [(1, "same".into()), (2, "same".into())]);
        assert!(disk_conflicts(&[slot(1, "one", Source::Disk), slot(2, "two", Source::Disk)]).is_empty());
    }
}
