//! Tauri commands for the explorer and theming; thin adapters over capy-core.

use std::path::{Path, PathBuf};

use capy_core::config::ConfigStore;
use capy_core::fs::{self, DirWatcher, Listing};
use capy_core::theme;
use serde_json::Value;
use tauri::State;

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

#[tauri::command]
pub fn fs_list(path: String) -> Result<Listing, String> {
    fs::list_dir(Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn fs_create(parent: String, relative: String, dir: bool) -> Result<String, String> {
    fs::create(Path::new(&parent), &relative, dir).map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn fs_rename(path: String, new_name: String) -> Result<String, String> {
    fs::rename(Path::new(&path), &new_name).map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn fs_trash(path: String) -> Result<(), String> {
    fs::trash(Path::new(&path))
}

#[tauri::command]
pub fn fs_watch(dirs: Vec<String>, watcher: State<Option<DirWatcher>>) {
    if let Some(w) = watcher.inner() {
        w.set(&dirs.into_iter().map(PathBuf::from).collect::<Vec<_>>());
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
        themes.extend(entries.flatten().filter_map(|e| e.file_name().to_str().map(str::to_owned)).filter(|n| n.ends_with(".json")));
    }
    themes
}

#[tauri::command]
pub fn config_set_key(name: String, key: String, value: Value, config: State<ConfigStore>) -> Result<(), String> {
    config.set_key(&name, &key, value)
}
