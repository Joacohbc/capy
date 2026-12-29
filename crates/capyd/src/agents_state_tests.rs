//! How rule readings drive the state of an agent. Each step of a script is one tick (one second).

use std::time::{Duration, Instant};

use capy_agents::RuleState::{self, Idle, Keep, Waiting, Working};
use capy_proto::AgentState;

use super::{has_notification, Reading, Tracker};

struct Script {
    tracker: Tracker,
    now: Instant,
}

impl Script {
    /// The agent is already in the foreground, so what the user types is for it.
    fn new() -> Self {
        let mut script = Self { tracker: Tracker::default(), now: Instant::now() };
        script.unknown();
        script
    }

    fn see(&mut self, reading: Reading) -> AgentState {
        self.now += Duration::from_secs(1);
        self.tracker.tick(self.now, Some("claude"), reading);
        self.tracker.state
    }

    fn rule(&mut self, state: RuleState) -> AgentState {
        self.see(Reading::Rule(state))
    }

    fn unknown(&mut self) -> AgentState {
        self.see(Reading::Unknown { prompt_visible: false })
    }

    fn type_text(&mut self) {
        self.tracker.on_input(self.now);
    }
}

#[test]
fn a_silent_agent_keeps_working_while_its_rule_says_so() {
    let mut s = Script::new();
    s.type_text();
    for second in 0..30 {
        assert_eq!(s.rule(Working), AgentState::Working, "second {second}");
    }
}

#[test]
fn output_at_a_free_prompt_is_not_work() {
    let mut s = Script::new();
    s.rule(Idle);
    s.tracker.on_output(s.now);
    assert_eq!(s.rule(Idle), AgentState::Idle, "a status line that repaints is not a turn");
}

#[test]
fn done_needs_two_readings_in_a_row_after_a_turn_of_the_user() {
    let mut s = Script::new();
    s.rule(Idle);
    s.type_text();
    assert_eq!(s.rule(Working), AgentState::Working);
    assert_eq!(s.rule(Idle), AgentState::Working, "one reading may be a flicker");
    assert_eq!(s.rule(Working), AgentState::Working);
    assert_eq!(s.rule(Idle), AgentState::Working, "the count starts again");
    assert_eq!(s.rule(Idle), AgentState::Done);
    assert_eq!(s.rule(Idle), AgentState::Done, "it stays until the user types");
    s.type_text();
    assert_eq!(s.rule(Idle), AgentState::Idle);
    assert_eq!(s.rule(Idle), AgentState::Idle, "a draft is not a finished turn");
}

#[test]
fn work_the_user_did_not_start_ends_in_idle() {
    let mut s = Script::new();
    s.rule(Working);
    s.rule(Idle);
    assert_eq!(s.rule(Idle), AgentState::Idle);
}

#[test]
fn waiting_shows_at_once_and_its_answer_continues_the_turn() {
    let mut s = Script::new();
    s.type_text();
    s.rule(Working);
    assert_eq!(s.rule(Waiting), AgentState::Waiting);
    s.type_text();
    assert_eq!(s.rule(Working), AgentState::Working);
    s.rule(Idle);
    assert_eq!(s.rule(Idle), AgentState::Done);
}

#[test]
fn a_dialog_that_closes_by_itself_does_not_stay_waiting() {
    let mut s = Script::new();
    s.type_text();
    s.rule(Working);
    s.rule(Waiting);
    s.rule(Idle);
    assert_eq!(s.rule(Idle), AgentState::Done);
}

#[test]
fn a_bell_does_not_beat_a_rule() {
    let mut s = Script::new();
    s.type_text();
    s.rule(Working);
    s.tracker.on_signal();
    assert_eq!(s.rule(Working), AgentState::Working);
    s.rule(Idle);
    s.tracker.on_signal();
    assert_eq!(s.rule(Idle), AgentState::Done);
    assert_eq!(s.unknown(), AgentState::Done, "a bell explained by a rule is not kept for later");
}

#[test]
fn keep_changes_nothing() {
    let mut s = Script::new();
    s.type_text();
    s.rule(Working);
    for _ in 0..5 {
        assert_eq!(s.rule(Keep), AgentState::Working);
    }
    s.rule(Waiting);
    s.tracker.on_signal();
    assert_eq!(s.rule(Keep), AgentState::Waiting);
}

#[test]
fn without_a_rule_the_activity_decides_as_before() {
    let mut s = Script::new();
    s.type_text();
    s.now += Duration::from_secs(1);
    s.tracker.on_output(s.now);
    assert_eq!(s.unknown(), AgentState::Working);
    s.now += Duration::from_secs(3);
    assert_eq!(s.unknown(), AgentState::Done);
    s.tracker.on_signal();
    assert_eq!(s.unknown(), AgentState::Waiting);
    s.type_text();
    assert_eq!(s.see(Reading::Unknown { prompt_visible: true }), AgentState::Waiting);
}

#[test]
fn progress_reports_are_not_notifications() {
    assert!(!has_notification(b"\x1b]9;4;1;50\x07"));
    assert!(!has_notification(b"\x1b]9;4;0;\x1b\\"));
    assert!(has_notification(b"\x1b]9;4 files changed\x07"));
    assert!(has_notification(b"\x1b]9;4;1;50\x07text\x1b]9;done\x07"));
    assert!(has_notification(b"\x1b]777;notify;t;b\x07"));
}

#[test]
fn a_turn_with_flickers_and_bells_announces_done_once() {
    let mut s = Script::new();
    s.type_text();
    let mut changes = Vec::new();
    for reading in [Working, Idle, Keep, Working, Idle, Keep, Idle, Idle, Keep, Idle] {
        s.tracker.on_signal();
        s.now += Duration::from_secs(1);
        if s.tracker.tick(s.now, Some("claude"), Reading::Rule(reading)) {
            changes.push(s.tracker.state);
        }
    }
    assert_eq!(changes, [AgentState::Working, AgentState::Done]);
}

#[test]
fn what_typing_changes_is_announced_and_a_dialog_is_announced_once() {
    let mut s = Script::new();
    let tick = |s: &mut Script, reading| {
        s.now += Duration::from_secs(1);
        s.tracker.tick(s.now, Some("claude"), Reading::Rule(reading))
    };
    s.type_text();
    assert!(tick(&mut s, Waiting));
    s.type_text();
    assert!(!tick(&mut s, Waiting), "moving inside a dialog does not ask again");
    s.type_text();
    assert!(tick(&mut s, Idle), "the answered dialog must not stay on the UI");
    assert_eq!(s.tracker.state, AgentState::Idle);
    assert!(!tick(&mut s, Idle));
}
