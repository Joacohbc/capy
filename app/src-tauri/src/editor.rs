//! Tauri commands for editor panels: versioned file IO, open-file watching, hot-exit backups and
//! the fuzzy file index.

use std::path::{Path, PathBuf};

use capy_core::backups::Backups;
use capy_core::files::{self, ReadError, TextFile, Version, WriteOutcome};
use capy_core::fs::DirWatcher;
use capy_core::index::{FileIndex, Results};
use tauri::State;

/// Watches the folders of open files; kept separate from the explorer watcher.
pub struct OpenFileWatcher(pub Option<DirWatcher>);

#[tauri::command]
pub async fn file_read(path: String) -> Result<TextFile, ReadError> {
    tauri::async_runtime::spawn_blocking(move || files::read_text(Path::new(&path)))
        .await
        .unwrap_or_else(|e| Err(ReadError::Io { message: e.to_string() }))
}

#[tauri::command]
pub fn file_write(path: String, text: String, expected: Option<Version>, force: bool) -> Result<WriteOutcome, String> {
    files::write_text(Path::new(&path), &text, expected, force).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn file_version(path: String) -> Option<Version> {
    files::current_version(Path::new(&path))
}

#[tauri::command]
pub fn file_watch(paths: Vec<String>, watcher: State<OpenFileWatcher>) {
    let Some(w) = &watcher.0 else { return };
    let mut dirs: Vec<PathBuf> = paths.iter().filter_map(|p| Path::new(p).parent().map(Path::to_path_buf)).collect();
    dirs.sort();
    dirs.dedup();
    w.set(&dirs);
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
pub async fn index_search(root: String, query: String, index: State<'_, std::sync::Arc<FileIndex>>) -> Result<Results, String> {
    let index = index.inner().clone();
    tauri::async_runtime::spawn_blocking(move || index.search(Path::new(&root), &query)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn index_invalidate(index: State<std::sync::Arc<FileIndex>>) {
    index.invalidate();
}

const MAX_BINARY_BYTES: u64 = 100 * 1024 * 1024;

/// Raw bytes for viewers (images, PDF), sent as a binary IPC response instead of JSON.
#[tauri::command]
pub async fn file_bytes(path: String) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if size > MAX_BINARY_BYTES {
            return Err(format!("archivo demasiado grande ({} MB)", size / 1024 / 1024));
        }
        std::fs::read(&path).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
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
