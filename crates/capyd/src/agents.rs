//! Agent detection: which coding agent runs in a session's foreground and whether it is working,
//! waiting for the user or done. Pure state transitions live here; `Session` feeds them.

use std::time::{Duration, Instant};

use capy_proto::{AgentSpec, AgentState};

pub const TICK: Duration = Duration::from_secs(1);
/// Output newer than this means the agent is working.
pub const ACTIVE_WINDOW: Duration = Duration::from_secs(3);
/// Output right after a keystroke is usually its echo, not the agent working.
pub const ECHO_WINDOW: Duration = Duration::from_millis(250);

pub fn default_agents() -> Vec<AgentSpec> {
    let spec = |name: &str, matches: &[&str], prompts: &[&str]| AgentSpec {
        name: name.into(),
        matches: matches.iter().map(|m| m.to_string()).collect(),
        prompts: prompts.iter().map(|p| p.to_string()).collect(),
    };
    vec![
        spec("claude", &["claude"], &["Do you want to proceed?", "Do you want to make this edit"]),
        spec("codex", &["codex"], &[]),
        spec("agy", &["agy", "antigravity"], &[]),
        spec("gemini", &["gemini"], &[]),
        spec("opencode", &["opencode"], &[]),
        spec("aider", &["aider"], &[]),
    ]
}

/// Names a process is known by: its `comm` plus the basenames of its first arguments, so
/// interpreter-launched CLIs (`node .../gemini`) are recognized too.
pub fn process_names(comm: &str, cmdline: &[u8]) -> Vec<String> {
    let mut names = vec![comm.trim().to_string()];
    for arg in cmdline.split(|b| *b == 0).filter(|a| !a.is_empty()).take(3) {
        let arg = String::from_utf8_lossy(arg);
        let base = arg.rsplit('/').next().unwrap_or(&arg);
        let base = base.strip_suffix(".js").or_else(|| base.strip_suffix(".mjs")).unwrap_or(base);
        names.push(base.to_string());
    }
    names
}

pub fn identify<'a>(names: &[String], agents: &'a [AgentSpec]) -> Option<&'a AgentSpec> {
    agents.iter().find(|a| a.matches.iter().any(|m| names.iter().any(|n| n == m)))
}

/// Reads the foreground process group's names from `/proc`.
pub fn foreground_names(pgid: i32) -> Option<Vec<String>> {
    let comm = std::fs::read_to_string(format!("/proc/{pgid}/comm")).ok()?;
    let cmdline = std::fs::read(format!("/proc/{pgid}/cmdline")).unwrap_or_default();
    Some(process_names(&comm, &cmdline))
}

#[derive(Debug, Clone)]
pub struct Tracker {
    pub agent: Option<String>,
    pub state: AgentState,
    last_output: Option<Instant>,
    last_input: Option<Instant>,
    /// Bell or OSC 9/777 since the user last typed.
    signal: bool,
}

impl Default for Tracker {
    fn default() -> Self {
        Self { agent: None, state: AgentState::Idle, last_output: None, last_input: None, signal: false }
    }
}

impl Tracker {
    pub fn on_output(&mut self, now: Instant) {
        let echo = self.last_input.is_some_and(|t| now.duration_since(t) < ECHO_WINDOW);
        if !echo {
            self.last_output = Some(now);
        }
    }

    pub fn on_input(&mut self, now: Instant) {
        self.last_input = Some(now);
        self.signal = false;
        if self.state == AgentState::Done {
            self.agent = None;
            self.state = AgentState::Idle;
        }
    }

    pub fn on_signal(&mut self) {
        self.signal = true;
    }

    /// Advances the state given the agent now in the foreground (if any) and whether the screen
    /// shows one of its prompts. Returns true when agent or state changed.
    pub fn tick(&mut self, now: Instant, detected: Option<&str>, prompt_visible: bool) -> bool {
        let before = (self.agent.clone(), self.state);
        match detected {
            Some(name) => {
                if self.agent.as_deref() != Some(name) {
                    self.signal = false;
                }
                self.agent = Some(name.to_string());
                let active = self.last_output.is_some_and(|t| now.duration_since(t) < ACTIVE_WINDOW);
                self.state = if self.signal || prompt_visible {
                    AgentState::Waiting
                } else if active {
                    AgentState::Working
                } else {
                    AgentState::Waiting
                };
            }
            None if self.agent.is_some() && self.state != AgentState::Done => self.state = AgentState::Done,
            None => {}
        }
        before != (self.agent.clone(), self.state)
    }

    /// The session's process exited: a running agent counts as done.
    pub fn on_exit(&mut self) -> bool {
        if self.agent.is_some() && self.state != AgentState::Done {
            self.state = AgentState::Done;
            return true;
        }
        false
    }
}

/// True when `bytes` carries an OSC 9 or OSC 777 desktop notification.
pub fn has_notification(bytes: &[u8]) -> bool {
    bytes.windows(4).any(|w| w == b"\x1b]9;") || bytes.windows(6).any(|w| w == b"\x1b]777;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_agents_by_comm_or_script_name() {
        let agents = default_agents();
        let names = process_names("node\n", b"node\0/usr/lib/node_modules/@google/gemini-cli/bin/gemini\0--yolo\0");
        assert_eq!(identify(&names, &agents).map(|a| a.name.as_str()), Some("gemini"));
        assert_eq!(identify(&process_names("claude", b"claude\0"), &agents).map(|a| a.name.as_str()), Some("claude"));
        assert_eq!(identify(&process_names("antigravity", b""), &agents).map(|a| a.name.as_str()), Some("agy"));
        assert!(identify(&process_names("zsh", b"-zsh\0"), &agents).is_none());
        assert!(identify(&process_names("vim", b"vim\0claude.md\0"), &agents).is_none());
    }

    #[test]
    fn working_waiting_done_idle() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut t = Tracker::default();
        assert!(!t.tick(at(0), None, false));
        assert_eq!(t.state, AgentState::Idle);

        t.on_input(at(0));
        t.on_output(at(100));
        assert!(t.tick(at(1000), Some("claude"), false));
        assert_eq!(t.state, AgentState::Waiting, "keystroke echo is not work");

        t.on_output(at(1500));
        t.tick(at(2000), Some("claude"), false);
        assert_eq!(t.state, AgentState::Working);

        t.tick(at(5000), Some("claude"), false);
        assert_eq!(t.state, AgentState::Waiting, "quiet agents wait for the user");

        t.on_output(at(5500));
        t.on_signal();
        t.tick(at(6000), Some("claude"), false);
        assert_eq!(t.state, AgentState::Waiting, "bell wins over recent output");

        t.on_input(at(6100));
        t.on_output(at(7000));
        t.tick(at(7100), Some("claude"), true);
        assert_eq!(t.state, AgentState::Waiting, "a visible prompt means waiting");

        assert!(t.tick(at(8000), None, false));
        assert_eq!((t.agent.as_deref(), t.state), (Some("claude"), AgentState::Done));
        assert!(!t.tick(at(9000), None, false), "done is stable");

        t.on_input(at(9500));
        assert_eq!((t.agent.as_deref(), t.state), (None, AgentState::Idle));
    }

    #[test]
    fn exit_marks_running_agents_done_and_osc_notifications_are_found() {
        let mut t = Tracker::default();
        assert!(!t.on_exit());
        t.tick(Instant::now(), Some("codex"), false);
        assert!(t.on_exit());
        assert_eq!(t.state, AgentState::Done);
        assert!(has_notification(b"abc\x1b]9;done\x07"));
        assert!(has_notification(b"\x1b]777;notify;t;b\x07"));
        assert!(!has_notification(b"\x1b]0;title\x07"));
    }
}
