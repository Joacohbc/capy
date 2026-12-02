//! Tauri commands for the explorer and theming, on this machine or the space's SSH host.

use std::path::PathBuf;
use std::sync::Arc;

use capy_core::config::ConfigStore;
use capy_core::fs::{DirWatcher, Listing};
use capy_core::theme;
use capy_rpc::RpcRequest;
use serde_json::Value;
use tauri::State;

use crate::remote::RemotePool;
use crate::workspace::{on, Workspaces};

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

#[tauri::command]
pub async fn fs_list(path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<Listing, String> {
    on(&ws, host, move |w| w.fs_list(path)).await
}

#[tauri::command]
pub async fn fs_create(parent: String, relative: String, dir: bool, host: Option<String>, ws: State<'_, Workspaces>) -> Result<String, String> {
    on(&ws, host, move |w| w.fs_create(parent, relative, dir)).await
}

#[tauri::command]
pub async fn fs_rename(path: String, new_name: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<String, String> {
    on(&ws, host, move |w| w.fs_rename(path, new_name)).await
}

#[tauri::command]
pub async fn fs_trash(path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<(), String> {
    on(&ws, host, move |w| w.fs_trash(path)).await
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
