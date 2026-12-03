use std::collections::HashSet;
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use capy_proto::{AgentSpec, DaemonMsg, SessionId, SessionInfo, SpawnSpec};

use crate::agents::{self, Tracker};
use crate::recovery::{self, SavedTerminalSession};
use capy_term::{SelectionKind, Size, TermEvent, Terminal};
use portable_pty::{native_pty_system, Child, ChildKiller, CommandBuilder, MasterPty, PtySize};

use crate::server::{ClientId, Hub};

const READ_BUFFER_BYTES: usize = 64 * 1024;

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct AgentRecovery {
    agent: Option<String>,
    started_unix: u64,
    conversation_id: Option<String>,
    /// True when `conversation_id` came directly from the agent's PTY output (highest priority).
    from_output: bool,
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
    subscribers: Mutex<HashSet<ClientId>>,
    tracker: Mutex<Tracker>,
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
            subscribers: Mutex::new(HashSet::new()),
            tracker: Mutex::new(Tracker::default()),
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
    pub fn agent_tick(&self, specs: &[AgentSpec], hub: &Hub) {
        if !lock(&self.info).alive {
            return;
        }
        let pgid = lock(&self.master).process_group_leader();
        // The root process counts too: an agent resumed directly or exec'd by `sh -c` is the
        // session's own process, and a plain shell never matches an agent anyway.
        let foreground = pgid.and_then(agents::foreground_names);
        let spec = foreground.as_deref().and_then(|names| agents::identify(names, specs));
        let prompt_visible = spec.is_some_and(|s| {
            if s.prompts.is_empty() {
                return false;
            }
            let screen = lock(&self.term).screen_text();
            s.prompts.iter().any(|p| screen.contains(p.as_str()))
        });
        let changed = lock(&self.tracker).tick(Instant::now(), spec.map(|s| s.name.as_str()), prompt_visible);
        if changed {
            self.publish_agent(hub);
        }
        if let (Some(s), Some(pgid)) = (spec, pgid) {
            hub.keep(self.id);
            let need_detect = {
                let mut rec = lock(&self.recovery);
                if rec.agent.as_deref() != Some(s.name.as_str()) {
                    *rec = AgentRecovery {
                        agent: Some(s.name.clone()),
                        started_unix: recovery::now_unix(),
                        conversation_id: None,
                        from_output: false,
                    };
                }
                !rec.from_output && rec.conversation_id.is_none()
            };
            if need_detect {
                let started = lock(&self.recovery).started_unix;
                let cwd = self.cwd();
                if let Some(id) = recovery::detect_live_conversation_id(&s.name, pgid, cwd.as_deref(), started) {
                    let mut rec = lock(&self.recovery);
                    if rec.agent.as_deref() == Some(s.name.as_str()) && !rec.from_output {
                        rec.conversation_id = Some(id);
                    }
                }
            }
        } else if !hub.is_shutting_down() && lock(&self.recovery).agent.is_some() {
            hub.forget_later(self.id);
        }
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
            rec.from_output = true;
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
        lock(&self.recovery).from_output
    }

    pub fn recovery_snapshot(&self) -> Option<SavedTerminalSession> {
        let rec = lock(&self.recovery);
        let agent = rec.agent.clone();
        let conversation_id = rec.conversation_id.clone();
        drop(rec);
        Some(SavedTerminalSession {
            session_id: self.id,
            cwd: self.cwd(),
            agent,
            conversation_id,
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

    pub fn subscribe(&self, client: ClientId) {
        lock(&self.subscribers).insert(client);
        self.notified.store(false, Ordering::Release);
        self.dirty.store(true, Ordering::Release);
    }

    pub fn unsubscribe(&self, client: ClientId) {
        lock(&self.subscribers).remove(&client);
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

    pub fn input(&self, bytes: &[u8]) -> std::io::Result<()> {
        lock(&self.tracker).on_input(Instant::now());
        {
            let mut term = lock(&self.term);
            term.scroll_to_bottom();
        }
        self.dirty.store(true, Ordering::Release);
        lock(&self.writer).write_all(bytes)
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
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

    pub fn frame(&self, full: bool) -> Vec<u8> {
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

/// Environment variables that identify a parent agent session rather than the user's shell.
pub fn is_inherited_agent_marker(key: &str) -> bool {
    key == "CLAUDECODE" || key == "AI_AGENT" || key.starts_with("CLAUDE_CODE_") || matches!(key, "CLAUDE_PID" | "CLAUDE_JOB_DIR" | "CLAUDE_EFFORT")
}

#[cfg(test)]
mod marker_tests {
    use super::is_inherited_agent_marker;

    #[test]
    fn strips_parent_agent_markers_only() {
        for key in ["CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_SESSION_ID", "CLAUDE_PID", "AI_AGENT"] {
            assert!(is_inherited_agent_marker(key), "{key}");
        }
        for key in ["ANTHROPIC_API_KEY", "CLAUDE_CONFIG_DIR", "PATH", "HOME"] {
            assert!(!is_inherited_agent_marker(key), "{key}");
        }
    }
}
