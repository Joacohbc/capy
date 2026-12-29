//! Agent detection: which coding agent runs in a session's foreground and whether it is working,
//! waiting for the user or done. Pure state transitions live here; `Session` feeds them.

use std::sync::Arc;
use std::time::{Duration, Instant};

use capy_agents::{RuleSet, RuleState};
use capy_proto::{AgentSpec, AgentState};

pub const TICK: Duration = Duration::from_secs(1);
/// Output newer than this means the agent is working.
pub const ACTIVE_WINDOW: Duration = Duration::from_secs(3);
/// Output right after a keystroke is usually its echo, not the agent working.
pub const ECHO_WINDOW: Duration = Duration::from_millis(250);

pub fn default_agents() -> Vec<AgentSpec> {
    capy_agents::catalog()
        .iter()
        .map(|agent| AgentSpec {
            name: agent.id.clone(),
            matches: agent.matches.clone(),
            prompts: agent.prompts.clone(),
            rules_version: agent.rules_version.clone(),
            rules: agent.rules.clone(),
        })
        .collect()
}

pub const MAX_AGENTS: usize = 64;

/// An agent the daemon looks for, with its rules compiled once.
#[derive(Debug)]
pub struct KnownAgent {
    pub spec: AgentSpec,
    rules: RuleSet,
}

pub fn known_agents(specs: Vec<AgentSpec>) -> Vec<Arc<KnownAgent>> {
    specs
        .into_iter()
        .take(MAX_AGENTS)
        .map(|spec| Arc::new(KnownAgent { rules: RuleSet::new(&spec.rules), spec }))
        .collect()
}

/// Names a process is known by: its `comm` plus the basenames of its first arguments, so
/// interpreter-launched CLIs (`node .../opencode`) are recognized too.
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

pub fn identify<'a>(names: &[String], agents: &'a [Arc<KnownAgent>]) -> Option<&'a Arc<KnownAgent>> {
    agents.iter().find(|a| a.spec.matches.iter().any(|m| names.iter().any(|n| n == m)))
}

/// Reads the foreground process group's names from `/proc`.
pub fn foreground_names(pgid: i32) -> Option<Vec<String>> {
    let comm = std::fs::read_to_string(format!("/proc/{pgid}/comm")).ok()?;
    let cmdline = std::fs::read(format!("/proc/{pgid}/cmdline")).unwrap_or_default();
    Some(process_names(&comm, &cmdline))
}

/// What one look at the terminal says about the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// One of the agent's rules matched.
    Rule(RuleState),
    /// No rule matched: the state comes from output activity, signals and `prompts`.
    Unknown { prompt_visible: bool },
}

/// Agent state for one terminal, following the agent's turn:
/// - `Working`: the agent is printing (beyond the echo of the user's keystrokes) or a rule sees it
///   working.
/// - `Waiting`: it asks for something (bell, OSC 9/777, one of its prompts on screen or a rule).
/// - `Done`: it went quiet or a rule saw its idle prompt twice in a row after working on something
///   the user gave it; stays until the user types.
/// - `Idle`: running but nothing to report (just started, or the user already looked).
/// Rule readings apply `Working` and `Waiting` at once; `Idle` ends a turn at the second reading in
/// a row; `Keep` changes nothing. A rule reading consumes a pending signal, except `Keep`.
/// When the agent leaves the foreground or the terminal exits, the agent is forgotten.
#[derive(Debug, Clone)]
pub struct Tracker {
    pub agent: Option<String>,
    pub state: AgentState,
    last_output: Option<Instant>,
    last_input: Option<Instant>,
    /// Bell or OSC 9/777 since the user last typed.
    signal: bool,
    /// The user typed to the agent since its last finished turn, so going quiet means "done".
    tasked: bool,
    idle_readings: u8,
    /// Agent and state `tick` last reported as a change; typing changes the state in between.
    announced: (Option<String>, AgentState),
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            agent: None,
            state: AgentState::Idle,
            last_output: None,
            last_input: None,
            signal: false,
            tasked: false,
            idle_readings: 0,
            announced: (None, AgentState::Idle),
        }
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
        self.idle_readings = 0;
        if self.agent.is_some() {
            self.tasked = true;
            if matches!(self.state, AgentState::Done | AgentState::Waiting) {
                self.state = AgentState::Idle;
            }
        }
    }

    pub fn on_signal(&mut self) {
        self.signal = true;
    }

    /// Advances the state given the agent now in the foreground (if any) and what the screen shows.
    /// Returns true when agent or state differ from the last ones it reported.
    pub fn tick(&mut self, now: Instant, detected: Option<&str>, reading: Reading) -> bool {
        let Some(name) = detected else {
            self.forget();
            return self.announce();
        };
        if self.agent.as_deref() != Some(name) {
            self.forget();
            self.agent = Some(name.to_string());
        }
        match reading {
            Reading::Rule(state) => self.tick_rule(state),
            Reading::Unknown { prompt_visible } => self.tick_unknown(now, prompt_visible),
        }
        self.announce()
    }

    fn announce(&mut self) -> bool {
        let current = (self.agent.clone(), self.state);
        let changed = self.announced != current;
        self.announced = current;
        changed
    }

    fn tick_rule(&mut self, rule: RuleState) {
        if rule == RuleState::Keep {
            return;
        }
        self.signal = false;
        match rule {
            RuleState::Working => {
                self.state = AgentState::Working;
                self.idle_readings = 0;
            }
            RuleState::Waiting => {
                self.state = AgentState::Waiting;
                self.idle_readings = 0;
            }
            RuleState::Idle => {
                self.idle_readings = self.idle_readings.saturating_add(1);
                if self.idle_readings < 2 || !matches!(self.state, AgentState::Working | AgentState::Waiting) {
                    return;
                }
                self.state = if self.tasked {
                    self.tasked = false;
                    AgentState::Done
                } else {
                    AgentState::Idle
                };
            }
            RuleState::Keep => {}
        }
    }

    fn tick_unknown(&mut self, now: Instant, prompt_visible: bool) {
        self.idle_readings = 0;
        let active = self.last_output.is_some_and(|t| now.duration_since(t) < ACTIVE_WINDOW);
        self.state = if self.signal || prompt_visible {
            AgentState::Waiting
        } else if active {
            AgentState::Working
        } else if self.state == AgentState::Working && self.tasked {
            self.tasked = false;
            AgentState::Done
        } else if self.state == AgentState::Working {
            AgentState::Idle
        } else {
            self.state
        };
    }

    /// The session's process exited: whatever agent ran there is gone.
    pub fn on_exit(&mut self) -> bool {
        self.forget();
        self.announce()
    }

    fn forget(&mut self) {
        self.agent = None;
        self.state = AgentState::Idle;
        self.signal = false;
        self.tasked = false;
        self.idle_readings = 0;
    }
}

impl KnownAgent {
    /// What the screen says about the agent and the rule that decided, if any.
    pub fn read_screen(&self, title: &str, screen: &str) -> (Reading, Option<String>) {
        if let Some((id, state)) = self.rules.evaluate(title, screen) {
            return (Reading::Rule(state), Some(id.to_string()));
        }
        let prompt_visible = self.spec.prompts.iter().any(|prompt| screen.contains(prompt.as_str()));
        (Reading::Unknown { prompt_visible }, None)
    }
}

/// True when `bytes` carries an OSC 9 or OSC 777 desktop notification, ignoring OSC 9;4
/// progress reports.
pub fn has_notification(bytes: &[u8]) -> bool {
    bytes.windows(6).any(|window| window == b"\x1b]777;")
        || bytes.windows(4).enumerate().any(|(index, window)| {
            if window != b"\x1b]9;" {
                return false;
            }
            let body = &bytes[index + 4..];
            let progress = body.starts_with(b"4;") && body.get(2).is_some_and(u8::is_ascii_digit);
            !progress
        })
}

#[cfg(test)]
#[path = "agents_state_tests.rs"]
mod state_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_agents_by_comm_or_script_name() {
        let agents = known_agents(default_agents());
        let names = process_names("node\n", b"node\0/usr/lib/node_modules/@google/gemini-cli/bin/gemini\0--yolo\0");
        assert!(identify(&names, &agents).is_none());
        let custom = known_agents(vec![AgentSpec { name: "gemini".into(), matches: vec!["gemini".into()], ..AgentSpec::default() }]);
        assert_eq!(identify(&names, &custom).map(|a| a.spec.name.as_str()), Some("gemini"));
        assert_eq!(identify(&process_names("claude", b"claude\0"), &agents).map(|a| a.spec.name.as_str()), Some("claude"));
        assert_eq!(identify(&process_names("antigravity", b""), &agents).map(|a| a.spec.name.as_str()), Some("agy"));
        assert!(identify(&process_names("zsh", b"-zsh\0"), &agents).is_none());
        assert!(identify(&process_names("vim", b"vim\0claude.md\0"), &agents).is_none());
    }

    #[test]
    fn follows_the_agent_turn() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut t = Tracker::default();
        assert!(!t.tick(at(0), None, Reading::Unknown { prompt_visible: false }));
        assert_eq!(t.state, AgentState::Idle);

        t.on_output(at(100));
        assert!(t.tick(at(500), Some("claude"), Reading::Unknown { prompt_visible: false }));
        assert_eq!(t.state, AgentState::Working, "startup banner");
        t.tick(at(4000), Some("claude"), Reading::Unknown { prompt_visible: false });
        assert_eq!(t.state, AgentState::Idle, "quiet after startup is not a finished task");

        t.on_input(at(5000));
        t.on_output(at(5100));
        t.tick(at(5200), Some("claude"), Reading::Unknown { prompt_visible: false });
        assert_eq!(t.state, AgentState::Idle, "keystroke echo is not work");
        t.on_output(at(5600));
        t.tick(at(6000), Some("claude"), Reading::Unknown { prompt_visible: false });
        assert_eq!(t.state, AgentState::Working);
        assert!(t.tick(at(9000), Some("claude"), Reading::Unknown { prompt_visible: false }));
        assert_eq!(t.state, AgentState::Done, "quiet after a task means the turn finished");
        assert!(!t.tick(at(12000), Some("claude"), Reading::Unknown { prompt_visible: false }), "done is stable while quiet");

        t.on_input(at(13000));
        assert_eq!(t.state, AgentState::Idle, "typing acknowledges done");
        t.on_output(at(13500));
        t.on_signal();
        t.tick(at(13600), Some("claude"), Reading::Unknown { prompt_visible: false });
        assert_eq!(t.state, AgentState::Waiting, "bell wins over recent output");
        t.on_input(at(14000));
        t.tick(at(14100), Some("claude"), Reading::Unknown { prompt_visible: true });
        assert_eq!(t.state, AgentState::Waiting, "a visible prompt means waiting");

        assert!(t.tick(at(15000), None, Reading::Unknown { prompt_visible: false }));
        assert_eq!((t.agent.as_deref(), t.state), (None, AgentState::Idle), "agent left the foreground");
    }

    #[test]
    fn an_agent_uses_the_rules_it_came_with_and_then_its_prompts() {
        let default = known_agents(default_agents());
        assert_eq!(default[0].read_screen("◐ task", ""), (Reading::Rule(RuleState::Working), Some("title_working".into())));
        let custom = known_agents(vec![AgentSpec { name: "claude".into(), prompts: vec!["Sure?".into()], ..AgentSpec::default() }]);
        assert_eq!(custom[0].read_screen("◐ task", "Sure?"), (Reading::Unknown { prompt_visible: true }, None));
        assert_eq!(custom[0].read_screen("", "text"), (Reading::Unknown { prompt_visible: false }, None));
    }

    #[test]
    fn the_number_of_agents_is_capped() {
        assert_eq!(known_agents(vec![AgentSpec::default(); MAX_AGENTS + 5]).len(), MAX_AGENTS);
    }

    #[test]
    fn keep_does_not_interrupt_consecutive_idle_readings() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut t = Tracker::default();
        t.tick(at(0), Some("claude"), Reading::Unknown { prompt_visible: false });
        t.on_input(at(100));
        t.tick(at(1000), Some("claude"), Reading::Rule(RuleState::Working));
        t.tick(at(2000), Some("claude"), Reading::Rule(RuleState::Idle));
        assert_eq!(t.state, AgentState::Working);
        t.tick(at(3000), Some("claude"), Reading::Rule(RuleState::Keep));
        assert_eq!(t.state, AgentState::Working);
        t.tick(at(4000), Some("claude"), Reading::Rule(RuleState::Idle));
        assert_eq!(t.state, AgentState::Done);
    }

    #[test]
    fn exit_forgets_the_agent_and_osc_notifications_are_found() {
        let mut t = Tracker::default();
        assert!(!t.on_exit());
        t.tick(Instant::now(), Some("codex"), Reading::Unknown { prompt_visible: false });
        assert!(t.on_exit());
        assert_eq!((t.agent.as_deref(), t.state), (None, AgentState::Idle));
        assert!(has_notification(b"abc\x1b]9;done\x07"));
        assert!(has_notification(b"\x1b]777;notify;t;b\x07"));
        assert!(!has_notification(b"\x1b]0;title\x07"));
    }
}
