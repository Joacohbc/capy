//! Terminal panels and the agents list: thin adapters over the local/SSH daemon pool.

use capy_proto::{AgentReport, AgentSpec, ClientMsg, DaemonMsg, SavedSessionInfo, SelectKind, SessionId, SessionInfo, SpawnSpec};

use crate::Channel;
use crate::state::HostState;

fn unexpected(other: DaemonMsg) -> String {
    format!("respuesta inesperada del daemon: {other:?}")
}

pub fn term_spawn(
    st: &HostState,
    host: Option<String>,
    cwd: Option<String>,
    argv: Option<Vec<String>>,
    restore_from: Option<SessionId>,
    cols: u16,
    rows: u16,
    events: Channel,
) -> Result<SessionInfo, String> {
    let daemon = st.daemons.get(host.as_deref())?;
    let mut env = Vec::new();
    if let Some(old_id) = restore_from {
        env.push(("CAPY_RESTORE_SESSION".into(), old_id.to_string()));
    }
    let spec = SpawnSpec { cwd: cwd.map(Into::into), argv: argv.unwrap_or_default(), env, cols, rows };
    match daemon.request(|req| ClientMsg::Spawn { req, spec })? {
        DaemonMsg::Spawned { info, .. } => {
            daemon.listen(info.id, events);
            Ok(info)
        }
        other => Err(unexpected(other)),
    }
}

pub fn term_saved_session(st: &HostState, host: Option<String>, id: SessionId) -> Result<Option<SavedSessionInfo>, String> {
    let daemon = st.daemons.get(host.as_deref())?;
    match daemon.request(|req| ClientMsg::SavedSession { req, id })? {
        DaemonMsg::SavedSession { session, .. } => Ok(session),
        other => Err(unexpected(other)),
    }
}

pub fn term_clear_saved_session(st: &HostState, host: Option<String>, id: SessionId) -> Result<(), String> {
    st.daemons
        .get(host.as_deref())?
        .send(ClientMsg::ClearSavedSession { id })
}

pub fn term_clear_recovery(st: &HostState, host: Option<String>) -> Result<u64, String> {
    let daemon = st.daemons.get(host.as_deref())?;
    match daemon.request(|req| ClientMsg::ClearRecovery { req })? {
        DaemonMsg::ClearedRecovery { count, .. } => Ok(count),
        other => Err(unexpected(other)),
    }
}

pub fn term_attach(st: &HostState, host: Option<String>, id: SessionId, events: Channel) -> Result<SessionInfo, String> {
    let daemon = st.daemons.get(host.as_deref())?;
    match daemon.request(|req| ClientMsg::Attach { req, id })? {
        DaemonMsg::Attached { info, .. } => {
            daemon.listen(id, events);
            Ok(info)
        }
        other => Err(unexpected(other)),
    }
}

pub fn term_detach(st: &HostState, host: Option<String>, id: SessionId) -> Result<(), String> {
    let daemon = st.daemons.get(host.as_deref())?;
    daemon.unlisten(id);
    daemon.send(ClientMsg::Detach { id })
}

pub fn term_kill(st: &HostState, host: Option<String>, id: SessionId) -> Result<(), String> {
    let daemon = st.daemons.get(host.as_deref())?;
    daemon.unlisten(id);
    daemon.send(ClientMsg::Kill { id })
}

pub fn term_input(st: &HostState, host: Option<String>, id: SessionId, data: String) -> Result<(), String> {
    st.daemons.get(host.as_deref())?.send(ClientMsg::Input { id, bytes: data.into_bytes() })
}

pub fn term_resize(st: &HostState, host: Option<String>, id: SessionId, cols: u16, rows: u16) -> Result<(), String> {
    st.daemons.get(host.as_deref())?.send(ClientMsg::Resize { id, cols, rows })
}

pub fn term_scroll(st: &HostState, host: Option<String>, id: SessionId, lines: i32) -> Result<(), String> {
    st.daemons.get(host.as_deref())?.send(ClientMsg::Scroll { id, lines })
}

/// The frame as `capy-term` encoded it, sent on as raw bytes (`frame.js` decodes it).
pub fn term_frame(st: &HostState, host: Option<String>, id: SessionId, full: bool) -> Result<Vec<u8>, String> {
    match st.daemons.get(host.as_deref())?.request(|req| ClientMsg::Frame { req, id, full })? {
        DaemonMsg::Frame { bytes, .. } => Ok(bytes),
        other => Err(unexpected(other)),
    }
}

pub fn term_select(st: &HostState, host: Option<String>, id: SessionId, action: String, col: u16, row: u16) -> Result<(), String> {
    let msg = match action.as_str() {
        "simple" => ClientMsg::SelectStart { id, col, row, kind: SelectKind::Simple },
        "word" => ClientMsg::SelectStart { id, col, row, kind: SelectKind::Word },
        "line" => ClientMsg::SelectStart { id, col, row, kind: SelectKind::Line },
        "update" => ClientMsg::SelectUpdate { id, col, row },
        "clear" => ClientMsg::SelectClear { id },
        other => return Err(format!("acción de selección desconocida: {other}")),
    };
    st.daemons.get(host.as_deref())?.send(msg)
}

pub fn term_selection_text(st: &HostState, host: Option<String>, id: SessionId) -> Result<Option<String>, String> {
    match st.daemons.get(host.as_deref())?.request(|req| ClientMsg::SelectionText { req, id })? {
        DaemonMsg::SelectionText { text, .. } => Ok(text),
        other => Err(unexpected(other)),
    }
}

pub fn term_list(st: &HostState, host: Option<String>) -> Result<Vec<SessionInfo>, String> {
    match st.daemons.get(host.as_deref())?.request(|req| ClientMsg::List { req })? {
        DaemonMsg::Sessions { sessions, .. } => Ok(sessions),
        other => Err(unexpected(other)),
    }
}

/// Of this machine: the number of each open terminal and when it started.
pub fn open_terminals(st: &HostState) -> Result<Vec<(u64, u64)>, String> {
    Ok(term_list(st, None)?.into_iter().filter(|terminal| terminal.alive).map(|terminal| (terminal.id, terminal.started_unix)).collect())
}

pub fn term_cwd(st: &HostState, host: Option<String>, id: SessionId) -> Result<Option<String>, String> {
    match st.daemons.get(host.as_deref())?.request(|req| ClientMsg::Cwd { req, id })? {
        DaemonMsg::Cwd { path, .. } => Ok(path.map(|p| p.to_string_lossy().into_owned())),
        other => Err(unexpected(other)),
    }
}

pub fn agents_listen(st: &HostState, events: Channel) -> Result<(), String> {
    st.daemons.listen_agents(events);
    Ok(())
}

pub fn agent_explain(st: &HostState, host: Option<String>, id: SessionId) -> Result<Option<AgentReport>, String> {
    let daemon = st.daemons.get(host.as_deref())?;
    match daemon.request(|req| ClientMsg::ExplainAgent { req, id })? {
        DaemonMsg::AgentExplained { report, .. } => Ok(report),
        other => Err(unexpected(other)),
    }
}

pub fn agents_set(st: &HostState, agents: Vec<AgentSpec>) -> Result<(), String> {
    st.daemons.set_agents(agents)
}
