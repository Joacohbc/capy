//! Tauri commands for editor panels: versioned file IO, open-file watching, local hot-exit
//! backups and fuzzy file index; routes file/index operations to `capy-rpc` for SSH spaces.

use std::path::Path;
use std::sync::Arc;

use capy_core::backups::Backups;
use capy_core::files::{ReadError, TextFile, Version, WriteOutcome};
use capy_core::fs::DirWatcher;
use capy_core::index::Results;
use capy_rpc::RpcRequest;
use tauri::State;

use crate::remote::RemotePool;
use crate::workspace::{on, Workspaces};

/// Watches the folders of open files; kept separate from the explorer watcher.
pub struct OpenFileWatcher(pub Option<DirWatcher>);

#[tauri::command]
pub async fn file_read(path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<TextFile, ReadError> {
    match on(&ws, host, move |w| w.file_read(path)).await {
        Ok(read) => read.map_err(ReadError::from),
        Err(message) => Err(ReadError::Io { message }),
    }
}

#[tauri::command]
pub async fn file_write(
    path: String,
    text: String,
    expected: Option<Version>,
    force: bool,
    host: Option<String>,
    ws: State<'_, Workspaces>,
) -> Result<WriteOutcome, String> {
    on(&ws, host, move |w| w.file_write(path, text, expected, force)).await.map(WriteOutcome::from)
}

/// `None` when the file is gone or the host cannot be reached.
#[tauri::command]
pub async fn file_version(path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<Option<Version>, String> {
    Ok(on(&ws, host, move |w| w.file_version(path)).await.ok().flatten())
}

#[tauri::command]
pub fn file_watch(paths: Vec<String>, host: Option<String>, watcher: State<OpenFileWatcher>, remotes: State<Arc<RemotePool>>) {
    match host.as_deref().filter(|h| !h.is_empty()) {
        None => {
            if let Some(w) = &watcher.0 {
                w.set(&capy_core::fs::parent_dirs(&paths));
            }
        }
        Some(h) => {
            if let Ok(worker) = remotes.worker(h) {
                let _ = worker.send(RpcRequest::FileWatch { paths });
            }
        }
    }
}

#[tauri::command]
pub fn backup_write(key: String, json: String, backups: State<Backups>) -> Result<(), String> {
    backups.write(&key, &json)
}

#[tauri::command]
pub fn backup_read(key: String, backups: State<Backups>) -> Result<Option<String>, String> {
    backups.read(&key)
}

#[tauri::command]
pub fn backup_delete(key: String, backups: State<Backups>) -> Result<(), String> {
    backups.delete(&key)
}

#[tauri::command]
pub fn backup_keys(backups: State<Backups>) -> Vec<String> {
    backups.keys()
}

#[tauri::command]
pub async fn index_search(root: String, query: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<Results, String> {
    on(&ws, host, move |w| w.index_search(root, query)).await
}

#[tauri::command]
pub async fn index_invalidate(host: Option<String>, ws: State<'_, Workspaces>) -> Result<(), String> {
    on(&ws, host, move |w| w.index_invalidate()).await
}

/// Raw bytes for viewers (images, PDF), sent as a binary IPC response instead of JSON.
#[tauri::command]
pub async fn file_bytes(path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<tauri::ipc::Response, String> {
    on(&ws, host, move |w| w.file_bytes(path)).await.map(tauri::ipc::Response::new)
}

/// Opens a local file with the desktop's default application.
#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    if !path.starts_with('/') || !Path::new(&path).exists() {
        return Err("ruta inválida".into());
    }
    let mut child = std::process::Command::new("xdg-open")
        .arg(&path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo abrir: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
