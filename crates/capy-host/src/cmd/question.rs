//! Types the answer to a question of an agent in its terminal, when its turn is over.

use capy_core::control::asker::{is_in_front, Process};
use capy_core::control::shelf::Shelf;
use capy_core::control;
use capy_proto::{AgentState, SessionInfo};
use std::time::Duration;

use crate::state::HostState;

/// Where the answer to a question goes.
#[derive(serde::Deserialize)]
pub struct Asker {
    id: String,
    terminal: u64,
    started: u64,
    agent: String,
    #[serde(default)]
    process: Option<Process>,
}

/// Time between the paste and Enter: an agent may still be reading the paste.
const PASTE_TIME: Duration = Duration::from_millis(150);

/// What happened with an answer.
#[derive(serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Delivery {
    Sent,
    /// Typed in the terminal; the user presses Enter.
    Typed,
    /// Another window already sent it, or is sending it.
    Taken,
}

/// Types the user's answer in the terminal of the agent that asked; `again` does it even if it was
/// already sent.
pub fn question_answer(st: &HostState, asker: Asker, text: String, enter: bool, again: bool) -> Result<Delivery, String> {
    let shelf = Shelf::questions();
    // Before taking the turn, so that another window does not take for sent what is refused here.
    if !again && shelf.is_claimed(&asker.id) {
        return Ok(Delivery::Taken);
    }
    check_asker(terminal_of(st, asker.terminal)?, &asker)?;
    let is_mine = shelf.claim(&asker.id).map_err(|e| format!("no se pudo reservar el envío: {e}"))?;
    if !is_mine && !again {
        return Ok(Delivery::Taken);
    }
    // Two that send it again at once would type it twice.
    let Some(_held) = shelf.hold(&asker.id).map_err(|e| format!("no se pudo reservar el envío: {e}"))? else {
        return Ok(Delivery::Taken);
    };
    type_answer(st, &asker, &text, enter).inspect_err(|_| {
        if is_mine {
            shelf.release(&asker.id);
        }
    })
}

fn terminal_of(st: &HostState, session: u64) -> Result<Option<SessionInfo>, String> {
    Ok(crate::cmd::term_list(st, None)?.into_iter().find(|s| s.id == session && s.alive))
}

/// Only for an agent that ended its turn: Enter would accept a permission request, and text would
/// interrupt its work.
fn check_asker(terminal: Option<SessionInfo>, asker: &Asker) -> Result<(), String> {
    let now = terminal.filter(|t| t.started_unix == asker.started).ok_or("la terminal del agente se cerró")?;
    if now.agent.as_ref() != Some(&asker.agent) {
        return Err(format!("{} ya no está en su terminal", asker.agent));
    }
    match now.agent_state {
        AgentState::Done | AgentState::Idle => Ok(()),
        AgentState::Working => Err(format!("{} todavía no terminó su turno", asker.agent)),
        AgentState::Waiting => Err(format!("{} muestra un aviso en su terminal: respóndelo primero", asker.agent)),
    }
}

fn type_answer(st: &HostState, asker: &Asker, text: &str, enter: bool) -> Result<Delivery, String> {
    check_asker(terminal_of(st, asker.terminal)?, asker)?;
    let send = |data: String| crate::cmd::term_input(st, None, asker.terminal, data);
    send(control::paste_of(text))?;
    // A window knows by itself whether the agent is still there; a browser only by its process.
    let is_there = || asker.process.as_ref().map_or(st.screens.is_none(), is_in_front);
    if !enter || !is_there() {
        return Ok(Delivery::Typed);
    }
    std::thread::sleep(PASTE_TIME);
    // It may have started something in the meantime. The text is there, so this is not a failure:
    // trying again would type it twice.
    let is_ready = terminal_of(st, asker.terminal).and_then(|terminal| check_asker(terminal, asker)).is_ok();
    Ok(if is_ready && is_there() && send("\r".into()).is_ok() { Delivery::Sent } else { Delivery::Typed })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asker() -> Asker {
        Asker { id: "q".into(), terminal: 7, started: 5, agent: "claude".into(), process: None }
    }

    #[test]
    fn an_answer_only_reaches_the_agent_that_asked_when_its_turn_is_over() {
        let asker = asker();
        let check = |agent: Option<&str>, agent_state, started_unix| {
            let info = SessionInfo { id: 7, cwd: None, argv: vec![], title: None, cols: 80, rows: 24, exit_code: None, alive: true, started_unix, agent: agent.map(String::from), agent_state };
            check_asker(Some(info), &asker)
        };
        assert_eq!(check(Some("claude"), AgentState::Done, 5), Ok(()));
        assert_eq!(check(Some("claude"), AgentState::Idle, 5), Ok(()));
        assert!(check(Some("claude"), AgentState::Working, 5).is_err());
        assert!(check(Some("claude"), AgentState::Waiting, 5).is_err(), "Enter would accept a permission request");
        assert!(check(Some("codex"), AgentState::Done, 5).is_err());
        assert!(check(None, AgentState::Idle, 5).is_err());
        assert!(check(Some("claude"), AgentState::Done, 6).is_err(), "another terminal with the same number");
        assert!(check_asker(None, &asker).is_err());
    }
}
