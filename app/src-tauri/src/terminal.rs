//! Tauri commands for terminal panels; thin adapters over the local/SSH daemon pool.

use std::sync::Arc;

use capy_proto::{ClientMsg, DaemonMsg, SavedSessionInfo, SelectKind, SessionId, SessionInfo, SpawnSpec};
use serde_json::Value;
use tauri::ipc::{Channel, Response};
use tauri::State;

use crate::daemon::DaemonPool;

type Daemons<'a> = State<'a, Arc<DaemonPool>>;

#[tauri::command]
pub async fn term_spawn(
    host: Option<String>,
    cwd: Option<String>,
    argv: Option<Vec<String>>,
    restore_from: Option<SessionId>,
    cols: u16,
    rows: u16,
    events: Channel<Value>,
    daemons: Daemons<'_>,
) -> Result<SessionInfo, String> {
    let pool = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let daemon = pool.get(host.as_deref())?;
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
            other => Err(format!("respuesta inesperada del daemon: {other:?}")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn term_saved_session(
    host: Option<String>,
    id: SessionId,
    daemons: Daemons<'_>,
) -> Result<Option<SavedSessionInfo>, String> {
    let pool = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let daemon = pool.get(host.as_deref())?;
        match daemon.request(|req| ClientMsg::SavedSession { req, id })? {
            DaemonMsg::SavedSession { session, .. } => Ok(session),
            other => Err(format!("respuesta inesperada del daemon: {other:?}")),
        }
    })
    .await
    .map_err(|e| format!("No se pudo leer la sesión guardada: {e}"))?
}

#[tauri::command]
pub async fn term_clear_saved_session(
    host: Option<String>,
    id: SessionId,
    daemons: Daemons<'_>,
) -> Result<(), String> {
    let pool = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let daemon = pool.get(host.as_deref())?;
        daemon.send(ClientMsg::ClearSavedSession { id })
    })
    .await
    .map_err(|e| format!("No se pudo limpiar la sesión guardada: {e}"))?
}

#[tauri::command]
pub async fn term_clear_recovery(host: Option<String>, daemons: Daemons<'_>) -> Result<u64, String> {
    let pool = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let daemon = pool.get(host.as_deref())?;
        match daemon.request(|req| ClientMsg::ClearRecovery { req })? {
            DaemonMsg::ClearedRecovery { count, .. } => Ok(count),
            other => Err(format!("respuesta inesperada del daemon: {other:?}")),
        }
    })
    .await
    .map_err(|e| format!("No se pudo limpiar el historial guardado: {e}"))?
}

#[tauri::command]
pub async fn term_attach(
    host: Option<String>,
    id: SessionId,
    events: Channel<Value>,
    daemons: Daemons<'_>,
) -> Result<SessionInfo, String> {
    let pool = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let daemon = pool.get(host.as_deref())?;
        match daemon.request(|req| ClientMsg::Attach { req, id })? {
            DaemonMsg::Attached { info, .. } => {
                daemon.listen(id, events);
                Ok(info)
            }
            other => Err(format!("respuesta inesperada del daemon: {other:?}")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn term_detach(host: Option<String>, id: SessionId, daemons: Daemons<'_>) -> Result<(), String> {
    let daemon = daemons.get(host.as_deref())?;
    daemon.unlisten(id);
    daemon.send(ClientMsg::Detach { id })
}

#[tauri::command]
pub fn term_kill(host: Option<String>, id: SessionId, daemons: Daemons<'_>) -> Result<(), String> {
    let daemon = daemons.get(host.as_deref())?;
    daemon.unlisten(id);
    daemon.send(ClientMsg::Kill { id })
}

#[tauri::command]
pub fn term_input(host: Option<String>, id: SessionId, data: String, daemons: Daemons<'_>) -> Result<(), String> {
    let daemon = daemons.get(host.as_deref())?;
    daemon.send(ClientMsg::Input { id, bytes: data.into_bytes() })
}

#[tauri::command]
pub fn term_resize(
    host: Option<String>,
    id: SessionId,
    cols: u16,
    rows: u16,
    daemons: Daemons<'_>,
) -> Result<(), String> {
    let daemon = daemons.get(host.as_deref())?;
    daemon.send(ClientMsg::Resize { id, cols, rows })
}

#[tauri::command]
pub fn term_scroll(host: Option<String>, id: SessionId, lines: i32, daemons: Daemons<'_>) -> Result<(), String> {
    let daemon = daemons.get(host.as_deref())?;
    daemon.send(ClientMsg::Scroll { id, lines })
}

#[tauri::command]
pub async fn term_frame(
    host: Option<String>,
    id: SessionId,
    full: bool,
    daemons: Daemons<'_>,
) -> Result<Response, String> {
    let pool = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let daemon = pool.get(host.as_deref())?;
        match daemon.request(|req| ClientMsg::Frame { req, id, full })? {
            DaemonMsg::Frame { bytes, .. } => Ok(Response::new(bytes)),
            other => Err(format!("respuesta inesperada del daemon: {other:?}")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn term_select(
    host: Option<String>,
    id: SessionId,
    action: String,
    col: u16,
    row: u16,
    daemons: Daemons<'_>,
) -> Result<(), String> {
    let daemon = daemons.get(host.as_deref())?;
    let msg = match action.as_str() {
        "simple" => ClientMsg::SelectStart { id, col, row, kind: SelectKind::Simple },
        "word" => ClientMsg::SelectStart { id, col, row, kind: SelectKind::Word },
        "line" => ClientMsg::SelectStart { id, col, row, kind: SelectKind::Line },
        "update" => ClientMsg::SelectUpdate { id, col, row },
        "clear" => ClientMsg::SelectClear { id },
        other => return Err(format!("acción de selección desconocida: {other}")),
    };
    daemon.send(msg)
}

#[tauri::command]
pub async fn term_selection_text(
    host: Option<String>,
    id: SessionId,
    daemons: Daemons<'_>,
) -> Result<Option<String>, String> {
    let pool = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let daemon = pool.get(host.as_deref())?;
        match daemon.request(|req| ClientMsg::SelectionText { req, id })? {
            DaemonMsg::SelectionText { text, .. } => Ok(text),
            other => Err(format!("respuesta inesperada del daemon: {other:?}")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn term_list(host: Option<String>, daemons: Daemons<'_>) -> Result<Vec<SessionInfo>, String> {
    let pool = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let daemon = pool.get(host.as_deref())?;
        match daemon.request(|req| ClientMsg::List { req })? {
            DaemonMsg::Sessions { sessions, .. } => Ok(sessions),
            other => Err(format!("respuesta inesperada del daemon: {other:?}")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn term_cwd(host: Option<String>, id: SessionId, daemons: Daemons<'_>) -> Result<Option<String>, String> {
    let pool = daemons.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let daemon = pool.get(host.as_deref())?;
        match daemon.request(|req| ClientMsg::Cwd { req, id })? {
            DaemonMsg::Cwd { path, .. } => Ok(path.map(|p| p.to_string_lossy().into_owned())),
            other => Err(format!("respuesta inesperada del daemon: {other:?}")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn agents_listen(events: Channel<Value>, daemons: Daemons<'_>) {
    daemons.listen_agents(events);
}

#[tauri::command]
pub fn agents_set(agents: Vec<capy_proto::AgentSpec>, daemons: Daemons<'_>) -> Result<(), String> {
    daemons.set_agents(agents)
}

/// Desktop notification through the session bus; failures are ignored (no notification daemon).
#[tauri::command]
pub async fn notify_desktop(title: String, body: String) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _ = notify_rust::Notification::new().appname("capy").summary(&title).body(&body).icon("utilities-terminal").show();
    })
    .await;
}

/// When the local clipboard holds an image, writes it as PNG under `/tmp/capy-prompts/` on the
/// space's machine and returns that path, so an agent in an SSH space can attach it (it cannot
/// read the user's clipboard). `None` when the clipboard holds no image. The image never crosses
/// the IPC: Rust reads, encodes and uploads it.
#[tauri::command]
pub async fn term_paste_image(
    app: tauri::AppHandle,
    host: Option<String>,
    ws: State<'_, crate::workspace::Workspaces>,
) -> Result<Option<String>, String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let Ok(image) = app.clipboard().read_image() else { return Ok(None) };
    let png = capy_core::paste::encode_png(image.rgba(), image.width(), image.height())?;
    let workspace = ws.get(host.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || {
        let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let name = capy_core::paste::paste_file_name(millis);
        let exported = workspace.export_prompt("paste".into(), String::new(), vec![(name.clone(), png)])?;
        Ok(Some(format!("{}/assets/{name}", exported.dir)))
    })
    .await
    .map_err(|e| e.to_string())?
}
