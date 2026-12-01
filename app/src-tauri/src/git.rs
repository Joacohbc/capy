//! Git commands for the UI. Slow operations (commit hooks, network) run off the main thread.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use capy_core::fs::DirWatcher;
use capy_core::git::{self, CommitMode, Diff, Hunk, HunkAction, Status};
use tauri::State;

/// Watches the active repository; `root` remembers which one to avoid re-walking it.
pub struct RepoWatcher {
    pub watcher: Option<DirWatcher>,
    pub root: Mutex<Option<PathBuf>>,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_status(dir: String) -> Result<Option<Status>, String> {
    blocking(move || git::status(Path::new(&dir))).await
}

#[tauri::command]
pub fn git_watch(root: Option<String>, watcher: State<RepoWatcher>) {
    let Some(w) = &watcher.watcher else { return };
    let root = root.map(PathBuf::from);
    let mut current = watcher.root.lock().unwrap_or_else(|e| e.into_inner());
    if *current == root {
        return;
    }
    w.set(&root.as_deref().map(git::watch_dirs).unwrap_or_default());
    *current = root;
}

#[tauri::command]
pub async fn git_diff(root: String, path: String, orig: Option<String>, staged: bool) -> Result<Diff, String> {
    blocking(move || git::diff(Path::new(&root), &path, orig.as_deref(), staged)).await
}

#[tauri::command]
pub async fn git_hunk(root: String, path: String, hunk: Hunk, action: HunkAction) -> Result<(), String> {
    blocking(move || git::apply_hunk(Path::new(&root), &path, hunk, action)).await
}

#[tauri::command]
pub async fn git_files(root: String, paths: Vec<String>, action: String) -> Result<(), String> {
    blocking(move || {
        let root = Path::new(&root);
        match action.as_str() {
            "stage" => git::stage(root, &paths),
            "unstage" => git::unstage(root, &paths),
            "discard" => git::discard(root, &paths),
            "delete" => git::delete_untracked(root, &paths),
            other => Err(format!("acción desconocida: {other}")),
        }
    })
    .await
}

#[tauri::command]
pub async fn git_commit(root: String, message: String, mode: CommitMode) -> Result<String, String> {
    blocking(move || git::commit(Path::new(&root), &message, mode)).await
}

#[tauri::command]
pub async fn git_head_pushed(root: String) -> Result<bool, String> {
    blocking(move || Ok(git::head_pushed(Path::new(&root)))).await
}

#[tauri::command]
pub async fn git_last_message(root: String) -> Result<Option<String>, String> {
    blocking(move || Ok(git::last_message(Path::new(&root)))).await
}

#[tauri::command]
pub async fn git_push(root: String) -> Result<String, String> {
    blocking(move || git::push(Path::new(&root))).await
}

#[tauri::command]
pub async fn git_pull(root: String) -> Result<String, String> {
    blocking(move || git::pull(Path::new(&root))).await
}
