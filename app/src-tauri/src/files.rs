//! Tauri commands for the explorer and theming; routes to local `capy-core` or remote `capy-rpc`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use capy_core::config::ConfigStore;
use capy_core::fs::{self, DirWatcher, Listing};
use capy_core::theme;
use capy_rpc::{RpcRequest, RpcResponse};
use serde_json::Value;
use tauri::State;

use crate::remote::RemotePool;

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

#[tauri::command]
pub async fn fs_list(path: String, host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<Listing, String> {
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => fs::list_dir(Path::new(&path)).map_err(|e| e.to_string()),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::FsList { req, path })? {
            RpcResponse::FsListing { listing, .. } => Ok(listing),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn fs_create(
    parent: String,
    relative: String,
    dir: bool,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<String, String> {
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => fs::create(Path::new(&parent), &relative, dir).map(|p| p.to_string_lossy().into_owned()),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::FsCreate { req, parent, relative, dir })? {
            RpcResponse::Path { path, .. } => Ok(path),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn fs_rename(
    path: String,
    new_name: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<String, String> {
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => fs::rename(Path::new(&path), &new_name).map(|p| p.to_string_lossy().into_owned()),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::FsRename { req, path, new_name })? {
            RpcResponse::Path { path, .. } => Ok(path),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn fs_trash(path: String, host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<(), String> {
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => fs::trash(Path::new(&path)),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::FsTrash { req, path })? {
            RpcResponse::Unit { .. } => Ok(()),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn fs_watch(
    dirs: Vec<String>,
    host: Option<String>,
    watcher: State<Option<DirWatcher>>,
    remotes: State<Arc<RemotePool>>,
) {
    match host.as_deref().filter(|h| !h.is_empty()) {
        None => {
            if let Some(w) = watcher.inner() {
                w.set(&dirs.into_iter().map(PathBuf::from).collect::<Vec<_>>());
            }
        }
        Some(h) => {
            if let Ok(worker) = remotes.worker(h) {
                let _ = worker.send(RpcRequest::FsWatch { dirs });
            }
        }
    }
}

#[tauri::command]
pub fn theme_load(value: String, config: State<ConfigStore>) -> Result<Value, String> {
    let path = theme::find_theme(&value, config.dir(), &home()).ok_or_else(|| format!("tema no encontrado: {value}"))?;
    theme::load_theme(&path)
}

#[tauri::command]
pub fn theme_list(config: State<ConfigStore>) -> Vec<String> {
    let mut themes = theme::installed_themes(&home());
    if let Ok(entries) = std::fs::read_dir(config.dir().join("themes")) {
        themes.extend(
            entries
                .flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_owned))
                .filter(|n| n.ends_with(".json")),
        );
    }
    themes
}

#[tauri::command]
pub fn config_set_key(name: String, key: String, value: Value, config: State<ConfigStore>) -> Result<(), String> {
    config.set_key(&name, &key, value)
}
