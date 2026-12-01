//! Git commands for the UI. Slow operations (commit hooks, network) run off the main thread.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use capy_core::fs::DirWatcher;
use capy_core::git::{self, Commit, CommitFile, CommitMode, Diff, Hunk, HunkAction, Stash, StashAction, StashMode, Status};
use serde_json::Value;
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

#[tauri::command]
pub async fn git_commit_diff(root: String, commit: String, path: String, orig: Option<String>) -> Result<Diff, String> {
    blocking(move || git::commit_diff(Path::new(&root), &commit, &path, orig.as_deref())).await
}

#[tauri::command]
pub async fn git_stash_list(root: String) -> Result<Vec<Stash>, String> {
    blocking(move || git::stash_list(Path::new(&root))).await
}

#[tauri::command]
pub async fn git_stash_push(root: String, mode: StashMode, message: String) -> Result<(), String> {
    blocking(move || git::stash_push(Path::new(&root), mode, &message)).await
}

#[tauri::command]
pub async fn git_stash_action(root: String, index: u32, action: StashAction) -> Result<(), String> {
    blocking(move || git::stash_action(Path::new(&root), index, action)).await
}

#[tauri::command]
pub async fn git_stash_clear(root: String) -> Result<(), String> {
    blocking(move || git::stash_clear(Path::new(&root))).await
}

#[tauri::command]
pub async fn git_log(root: String, branch: String, query: String, skip: u32) -> Result<Vec<Commit>, String> {
    blocking(move || git::log(Path::new(&root), &branch, &query, skip)).await
}

#[tauri::command]
pub async fn git_branches(root: String) -> Result<Vec<String>, String> {
    blocking(move || git::branches(Path::new(&root))).await
}

#[tauri::command]
pub async fn git_commit_files(root: String, commit: String) -> Result<Vec<CommitFile>, String> {
    blocking(move || git::commit_files(Path::new(&root), &commit)).await
}

const PR_STATES: [&str; 4] = ["open", "closed", "merged", "all"];
const PR_FIELDS: &str = "number,title,author,state,isDraft,headRefName,updatedAt,url";

fn gh_available() -> bool {
    Command::new("gh").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

#[tauri::command]
pub async fn gh_available_cmd() -> Result<bool, String> {
    blocking(|| Ok(gh_available())).await
}

/// `null` when `gh` is not installed, so the UI can show the `no gh` badge.
#[tauri::command]
pub async fn gh_prs(root: String, state: String, query: String) -> Result<Option<Value>, String> {
    blocking(move || {
        if !gh_available() {
            return Ok(None);
        }
        let state = if PR_STATES.contains(&state.as_str()) { state } else { "open".into() };
        let mut c = Command::new("gh");
        c.current_dir(&root).env("GH_PROMPT_DISABLED", "1").stdin(Stdio::null());
        c.args(["pr", "list", "--limit", "50", "--json", PR_FIELDS, "--state", &state]);
        if !query.trim().is_empty() {
            c.arg("--search").arg(query.trim());
        }
        let out = c.output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        serde_json::from_slice(&out.stdout).map(Some).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn gh_pr_checkout(root: String, number: u32) -> Result<(), String> {
    blocking(move || {
        let out = Command::new("gh").current_dir(&root).env("GH_PROMPT_DISABLED", "1").stdin(Stdio::null()).args(["pr", "checkout", &number.to_string()]).output().map_err(|e| e.to_string())?;
        if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
    })
    .await
}

/// Starts a GUI program without waiting for it; a thread reaps it so it never lingers as a zombie.
fn launch(program: &str, arg: &str) -> Result<(), String> {
    let mut child = Command::new(program)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo abrir {program}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    let local = ["http://localhost:", "http://127.0.0.1:", "http://[::1]:"].iter().any(|p| url.starts_with(p));
    if !url.starts_with("https://") && !local {
        return Err("solo se abren enlaces https o http locales".into());
    }
    launch("xdg-open", &url)
}

#[tauri::command]
pub fn open_in_vscode(path: String) -> Result<(), String> {
    if !path.starts_with('/') {
        return Err("ruta inválida".into());
    }
    launch("code", &path)
}
