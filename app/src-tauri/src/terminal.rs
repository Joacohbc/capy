//! Tauri commands for terminal panels; thin adapters over the daemon client.

use std::sync::Arc;

use capy_core::recovery::{SavedTerminalSession, TerminalRecoveryStore};
use capy_proto::{ClientMsg, DaemonMsg, SelectKind, SessionId, SessionInfo, SpawnSpec};
use serde_json::Value;
use tauri::ipc::{Channel, Response};
use tauri::State;

use crate::daemon::DaemonClient;

type Daemon<'a> = State<'a, Arc<DaemonClient>>;
type Recovery<'a> = State<'a, Arc<TerminalRecoveryStore>>;

#[tauri::command]
pub fn term_spawn(
    cwd: Option<String>,
    argv: Option<Vec<String>>,
    restore_from: Option<SessionId>,
    cols: u16,
    rows: u16,
    events: Channel<Value>,
    daemon: Daemon,
) -> Result<SessionInfo, String> {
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
        other => Err(format!("unexpected reply: {other:?}")),
    }
}

#[tauri::command]
pub async fn term_saved_session(id: SessionId, recovery: Recovery<'_>) -> Result<Option<SavedTerminalSession>, String> {
    let store = recovery.inner().clone();
    tauri::async_runtime::spawn_blocking(move || store.get(id))
        .await
        .map_err(|e| format!("No se pudo leer la sesión guardada: {e}"))
}

#[tauri::command]
pub async fn term_clear_saved_session(id: SessionId, recovery: Recovery<'_>) -> Result<(), String> {
    let store = recovery.inner().clone();
    tauri::async_runtime::spawn_blocking(move || store.remove(id))
        .await
        .map_err(|e| format!("No se pudo limpiar la sesión guardada: {e}"))?
        .map_err(|e| format!("No se pudo limpiar la sesión guardada: {e}"))
}

#[tauri::command]
pub async fn term_clear_recovery(recovery: Recovery<'_>) -> Result<usize, String> {
    let store = recovery.inner().clone();
    tauri::async_runtime::spawn_blocking(move || store.clear_all())
        .await
        .map_err(|e| format!("No se pudo limpiar el historial guardado: {e}"))?
        .map_err(|e| format!("No se pudo limpiar el historial guardado: {e}"))
}

#[tauri::command]
pub fn term_attach(id: SessionId, events: Channel<Value>, daemon: Daemon) -> Result<SessionInfo, String> {
    match daemon.request(|req| ClientMsg::Attach { req, id })? {
        DaemonMsg::Attached { info, .. } => {
            daemon.listen(id, events);
            Ok(info)
        }
        other => Err(format!("unexpected reply: {other:?}")),
    }
}

#[tauri::command]
pub fn term_detach(id: SessionId, daemon: Daemon) -> Result<(), String> {
    daemon.unlisten(id);
    daemon.send(ClientMsg::Detach { id })
}

#[tauri::command]
pub fn term_kill(id: SessionId, daemon: Daemon) -> Result<(), String> {
    daemon.unlisten(id);
    daemon.send(ClientMsg::Kill { id })
}

#[tauri::command]
pub fn term_input(id: SessionId, data: String, daemon: Daemon) -> Result<(), String> {
    daemon.send(ClientMsg::Input { id, bytes: data.into_bytes() })
}

#[tauri::command]
pub fn term_resize(id: SessionId, cols: u16, rows: u16, daemon: Daemon) -> Result<(), String> {
    daemon.send(ClientMsg::Resize { id, cols, rows })
}

#[tauri::command]
pub fn term_scroll(id: SessionId, lines: i32, daemon: Daemon) -> Result<(), String> {
    daemon.send(ClientMsg::Scroll { id, lines })
}

#[tauri::command]
pub fn term_frame(id: SessionId, full: bool, daemon: Daemon) -> Result<Response, String> {
    match daemon.request(|req| ClientMsg::Frame { req, id, full })? {
        DaemonMsg::Frame { bytes, .. } => Ok(Response::new(bytes)),
        other => Err(format!("unexpected reply: {other:?}")),
    }
}

#[tauri::command]
pub fn term_select(id: SessionId, action: String, col: u16, row: u16, daemon: Daemon) -> Result<(), String> {
    let msg = match action.as_str() {
        "simple" => ClientMsg::SelectStart { id, col, row, kind: SelectKind::Simple },
        "word" => ClientMsg::SelectStart { id, col, row, kind: SelectKind::Word },
        "line" => ClientMsg::SelectStart { id, col, row, kind: SelectKind::Line },
        "update" => ClientMsg::SelectUpdate { id, col, row },
        "clear" => ClientMsg::SelectClear { id },
        other => return Err(format!("unknown selection action {other}")),
    };
    daemon.send(msg)
}

#[tauri::command]
pub fn term_selection_text(id: SessionId, daemon: Daemon) -> Result<Option<String>, String> {
    match daemon.request(|req| ClientMsg::SelectionText { req, id })? {
        DaemonMsg::SelectionText { text, .. } => Ok(text),
        other => Err(format!("unexpected reply: {other:?}")),
    }
}

#[tauri::command]
pub fn term_list(daemon: Daemon) -> Result<Vec<SessionInfo>, String> {
    match daemon.request(|req| ClientMsg::List { req })? {
        DaemonMsg::Sessions { sessions, .. } => Ok(sessions),
        other => Err(format!("unexpected reply: {other:?}")),
    }
}

#[tauri::command]
pub fn term_cwd(id: SessionId, daemon: Daemon) -> Result<Option<String>, String> {
    match daemon.request(|req| ClientMsg::Cwd { req, id })? {
        DaemonMsg::Cwd { path, .. } => Ok(path.map(|p| p.to_string_lossy().into_owned())),
        other => Err(format!("unexpected reply: {other:?}")),
    }
}

#[tauri::command]
pub fn agents_listen(events: Channel<Value>, daemon: Daemon) {
    daemon.listen_agents(events);
}

#[tauri::command]
pub fn agents_set(agents: Vec<capy_proto::AgentSpec>, daemon: Daemon) -> Result<(), String> {
    daemon.set_agents(agents)
}

/// Desktop notification through the session bus; failures are ignored (no notification daemon).
#[tauri::command]
pub async fn notify_desktop(title: String, body: String) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _ = notify_rust::Notification::new().appname("capy").summary(&title).body(&body).icon("utilities-terminal").show();
    })
    .await;
}
