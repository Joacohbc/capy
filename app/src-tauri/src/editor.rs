//! Tauri commands for editor panels: versioned file IO, open-file watching, local hot-exit
//! backups and fuzzy file index; routes file/index operations to `capy-rpc` for SSH spaces.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use capy_core::backups::Backups;
use capy_core::files::{self, ReadError, TextFile, Version, WriteOutcome};
use capy_core::fs::DirWatcher;
use capy_core::index::{FileIndex, Results};
use capy_rpc::{RpcRequest, RpcResponse};
use tauri::State;

use crate::remote::RemotePool;

/// Watches the folders of open files; kept separate from the explorer watcher.
pub struct OpenFileWatcher(pub Option<DirWatcher>);

#[tauri::command]
pub async fn file_read(
    path: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<TextFile, ReadError> {
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => files::read_text(Path::new(&path)),
        Some(h) => {
            let worker = remotes.worker(h).map_err(|message| ReadError::Io { message })?;
            match worker
                .request(|req| RpcRequest::FileRead { req, path })
                .map_err(|message| ReadError::Io { message })?
            {
                RpcResponse::FileReadOk { file, .. } => Ok(file),
                RpcResponse::FileReadErr { error, .. } => Err(error.into()),
                other => Err(ReadError::Io { message: format!("respuesta inesperada: {other:?}") }),
            }
        }
    })
    .await
    .unwrap_or_else(|e| Err(ReadError::Io { message: e.to_string() }))
}

#[tauri::command]
pub async fn file_write(
    path: String,
    text: String,
    expected: Option<Version>,
    force: bool,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<WriteOutcome, String> {
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => files::write_text(Path::new(&path), &text, expected, force).map_err(|e| e.to_string()),
        Some(h) => match remotes
            .worker(h)?
            .request(|req| RpcRequest::FileWrite { req, path, text, expected, force })?
        {
            RpcResponse::FileWrite { outcome, .. } => Ok(outcome.into()),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn file_version(
    path: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Option<Version>, String> {
    let remotes = remotes.inner().clone();
    Ok(tauri::async_runtime::spawn_blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => files::current_version(Path::new(&path)),
        Some(h) => match remotes.worker(h).ok()?.request(|req| RpcRequest::FileVersion { req, path }).ok()? {
            RpcResponse::FileVersion { version, .. } => version,
            _ => None,
        },
    })
    .await
    .ok()
    .flatten())
}

#[tauri::command]
pub fn file_watch(
    paths: Vec<String>,
    host: Option<String>,
    watcher: State<OpenFileWatcher>,
    remotes: State<Arc<RemotePool>>,
) {
    match host.as_deref().filter(|h| !h.is_empty()) {
        None => {
            let Some(w) = &watcher.0 else { return };
            let mut dirs: Vec<PathBuf> =
                paths.iter().filter_map(|p| Path::new(p).parent().map(Path::to_path_buf)).collect();
            dirs.sort();
            dirs.dedup();
            w.set(&dirs);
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
pub async fn index_search(
    root: String,
    query: String,
    host: Option<String>,
    index: State<'_, Arc<FileIndex>>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Results, String> {
    let index = index.inner().clone();
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => Ok(index.search(Path::new(&root), &query)),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::IndexSearch { req, root, query })? {
            RpcResponse::IndexResults { results, .. } => Ok(results),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn index_invalidate(
    host: Option<String>,
    index: State<Arc<FileIndex>>,
    remotes: State<Arc<RemotePool>>,
) {
    match host.as_deref().filter(|h| !h.is_empty()) {
        None => index.invalidate(),
        Some(h) => {
            if let Ok(worker) = remotes.worker(h) {
                let _ = worker.send(RpcRequest::IndexInvalidate);
            }
        }
    }
}

const MAX_BINARY_BYTES: u64 = 100 * 1024 * 1024;

/// Raw bytes for viewers (images, PDF), sent as a binary IPC response instead of JSON.
#[tauri::command]
pub async fn file_bytes(
    path: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<tauri::ipc::Response, String> {
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => {
            let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
            if size > MAX_BINARY_BYTES {
                return Err(format!("archivo demasiado grande ({} MB)", size / 1024 / 1024));
            }
            std::fs::read(&path).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
        }
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::FileBytes { req, path })? {
            RpcResponse::FileBytes { bytes, .. } => Ok(tauri::ipc::Response::new(bytes)),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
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
