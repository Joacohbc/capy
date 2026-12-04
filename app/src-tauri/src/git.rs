//! Git and `gh` commands for the UI, on this machine or the space's SSH host (see `workspace`).

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use capy_core::fs::DirWatcher;
use capy_core::gh::{self, GithubMarkdown, PullRequest};
use capy_core::git::{
    self, Commit, CommitFile, CommitMode, CompareSummary, Diff, DiffTarget, FileAction, Hunk, HunkAction, Stash, StashAction, StashMode, Status, Worktree,
};
use capy_rpc::RpcRequest;
use tauri::State;

use crate::remote::RemotePool;
use crate::workspace::{on, Workspaces};

type Ws<'a> = State<'a, Workspaces>;

/// Watches the active repositories; `roots` remembers which ones to avoid re-walking them.
pub struct RepoWatcher {
    pub watcher: Option<DirWatcher>,
    pub roots: Mutex<Vec<PathBuf>>,
}

#[tauri::command]
pub async fn git_status(dir: String, host: Option<String>, ws: Ws<'_>) -> Result<Option<Status>, String> {
    on(&ws, host, move |w| w.git_status(dir)).await
}

#[tauri::command]
pub async fn git_discover(dir: String, max_depth: u32, host: Option<String>, ws: Ws<'_>) -> Result<Vec<String>, String> {
    on(&ws, host, move |w| w.git_discover(dir, max_depth)).await
}

#[tauri::command]
pub async fn git_worktrees(root: String, host: Option<String>, ws: Ws<'_>) -> Result<Vec<Worktree>, String> {
    on(&ws, host, move |w| w.git_worktrees(root)).await
}

#[tauri::command]
pub fn git_watch(roots: Vec<String>, host: Option<String>, watcher: State<RepoWatcher>, remotes: State<Arc<RemotePool>>) {
    if let Some(h) = host.as_deref().filter(|h| !h.is_empty()) {
        if let Ok(worker) = remotes.worker(h) {
            let _ = worker.send(RpcRequest::GitWatch { roots });
        }
        return;
    }
    let Some(w) = &watcher.watcher else { return };
    let next: Vec<PathBuf> = roots.into_iter().map(PathBuf::from).collect();
    let mut current = watcher.roots.lock().unwrap_or_else(|e| e.into_inner());
    if *current == next {
        return;
    }
    w.set(&git::watch_dirs_many(&next));
    *current = next;
}

#[tauri::command]
pub async fn git_diff(root: String, path: String, orig: Option<String>, staged: bool, host: Option<String>, ws: Ws<'_>) -> Result<Diff, String> {
    on(&ws, host, move |w| w.git_diff(root, path, orig, staged)).await
}

#[tauri::command]
pub async fn git_hunk(root: String, path: String, hunk: Hunk, action: HunkAction, host: Option<String>, ws: Ws<'_>) -> Result<(), String> {
    on(&ws, host, move |w| w.git_hunk(root, path, hunk, action)).await
}

#[tauri::command]
pub async fn git_files(root: String, paths: Vec<String>, action: FileAction, host: Option<String>, ws: Ws<'_>) -> Result<(), String> {
    on(&ws, host, move |w| w.git_files(root, paths, action)).await
}

#[tauri::command]
pub async fn git_commit(root: String, message: String, mode: CommitMode, host: Option<String>, ws: Ws<'_>) -> Result<String, String> {
    on(&ws, host, move |w| w.git_commit(root, message, mode)).await
}

#[tauri::command]
pub async fn git_head_pushed(root: String, host: Option<String>, ws: Ws<'_>) -> Result<bool, String> {
    on(&ws, host, move |w| w.git_head_pushed(root)).await
}

#[tauri::command]
pub async fn git_last_message(root: String, host: Option<String>, ws: Ws<'_>) -> Result<Option<String>, String> {
    on(&ws, host, move |w| w.git_last_message(root)).await
}

#[tauri::command]
pub async fn git_push(root: String, host: Option<String>, ws: Ws<'_>) -> Result<String, String> {
    on(&ws, host, move |w| w.git_push(root)).await
}

#[tauri::command]
pub async fn git_pull(root: String, host: Option<String>, ws: Ws<'_>) -> Result<String, String> {
    on(&ws, host, move |w| w.git_pull(root)).await
}

#[tauri::command]
pub async fn git_commit_diff(root: String, commit: String, path: String, orig: Option<String>, host: Option<String>, ws: Ws<'_>) -> Result<Diff, String> {
    on(&ws, host, move |w| w.git_commit_diff(root, commit, path, orig)).await
}

#[tauri::command]
pub async fn git_stash_list(root: String, host: Option<String>, ws: Ws<'_>) -> Result<Vec<Stash>, String> {
    on(&ws, host, move |w| w.git_stash_list(root)).await
}

#[tauri::command]
pub async fn git_stash_push(root: String, mode: StashMode, message: String, host: Option<String>, ws: Ws<'_>) -> Result<(), String> {
    on(&ws, host, move |w| w.git_stash_push(root, mode, message)).await
}

#[tauri::command]
pub async fn git_stash_action(root: String, index: u32, action: StashAction, host: Option<String>, ws: Ws<'_>) -> Result<(), String> {
    on(&ws, host, move |w| w.git_stash_action(root, index, action)).await
}

#[tauri::command]
pub async fn git_stash_clear(root: String, host: Option<String>, ws: Ws<'_>) -> Result<(), String> {
    on(&ws, host, move |w| w.git_stash_clear(root)).await
}

#[tauri::command]
pub async fn git_log(root: String, branch: String, query: String, skip: u32, host: Option<String>, ws: Ws<'_>) -> Result<Vec<Commit>, String> {
    on(&ws, host, move |w| w.git_log(root, branch, query, skip)).await
}

#[tauri::command]
pub async fn git_branches(root: String, host: Option<String>, ws: Ws<'_>) -> Result<Vec<String>, String> {
    on(&ws, host, move |w| w.git_branches(root)).await
}

#[tauri::command]
pub async fn git_refs(root: String, host: Option<String>, ws: Ws<'_>) -> Result<Vec<String>, String> {
    on(&ws, host, move |w| w.git_refs(root)).await
}

#[tauri::command]
pub async fn git_commit_files(root: String, commit: String, host: Option<String>, ws: Ws<'_>) -> Result<Vec<CommitFile>, String> {
    on(&ws, host, move |w| w.git_commit_files(root, commit)).await
}

#[tauri::command]
pub async fn git_compare_files(root: String, base: String, head: String, three_dot: bool, host: Option<String>, ws: Ws<'_>) -> Result<CompareSummary, String> {
    on(&ws, host, move |w| w.git_compare_files(root, base, head, three_dot)).await
}

#[tauri::command]
pub async fn git_compare_diff(
    root: String,
    base: String,
    head: String,
    path: String,
    orig: Option<String>,
    three_dot: bool,
    host: Option<String>,
    ws: Ws<'_>,
) -> Result<Diff, String> {
    on(&ws, host, move |w| w.git_compare_diff(root, base, head, path, orig, three_dot)).await
}

#[tauri::command]
pub async fn git_compare_diff_batch(
    root: String,
    base: String,
    head: String,
    files: Vec<DiffTarget>,
    three_dot: bool,
    host: Option<String>,
    ws: Ws<'_>,
) -> Result<Vec<Diff>, String> {
    on(&ws, host, move |w| w.git_compare_diff_batch(root, base, head, files, three_dot)).await
}

#[tauri::command]
pub async fn gh_available_cmd(host: Option<String>, ws: Ws<'_>) -> Result<bool, String> {
    on(&ws, host, move |w| w.gh_available()).await
}

/// `null` when `gh` is not installed, so the UI can show the `no gh` badge.
#[tauri::command]
pub async fn gh_prs(root: String, state: String, query: String, host: Option<String>, ws: Ws<'_>) -> Result<Option<Vec<PullRequest>>, String> {
    on(&ws, host, move |w| w.gh_prs(root, state, query)).await
}

#[tauri::command]
pub async fn gh_pr_checkout(root: String, number: u32, host: Option<String>, ws: Ws<'_>) -> Result<(), String> {
    on(&ws, host, move |w| w.gh_pr_checkout(root, number)).await
}

#[tauri::command]
pub async fn gh_pr_files(
    root: String,
    number: u32,
    base_oid: Option<String>,
    head_oid: Option<String>,
    host: Option<String>,
    ws: Ws<'_>,
) -> Result<CompareSummary, String> {
    on(&ws, host, move |w| w.gh_pr_files(root, number, base_oid, head_oid)).await
}

#[tauri::command]
pub async fn gh_pr_file_diff(
    root: String,
    number: u32,
    base_oid: Option<String>,
    head_oid: Option<String>,
    path: String,
    orig: Option<String>,
    host: Option<String>,
    ws: Ws<'_>,
) -> Result<Diff, String> {
    on(&ws, host, move |w| w.gh_pr_file_diff(root, number, base_oid, head_oid, path, orig)).await
}

#[tauri::command]
pub async fn gh_pr_diff_batch(
    root: String,
    number: u32,
    base_oid: Option<String>,
    head_oid: Option<String>,
    files: Vec<DiffTarget>,
    host: Option<String>,
    ws: Ws<'_>,
) -> Result<Vec<Diff>, String> {
    on(&ws, host, move |w| w.gh_pr_diff_batch(root, number, base_oid, head_oid, files)).await
}

#[tauri::command]
pub async fn gh_render_markdown(text: String, path: Option<String>, host: Option<String>) -> Result<GithubMarkdown, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let context = if host.as_deref().is_none_or(|h| h.is_empty()) {
            path.as_deref().and_then(|p| gh::detect_github_context(std::path::Path::new(p)))
        } else {
            None
        };
        gh::render_markdown(&text, context.as_deref())
    })
    .await
    .map_err(|e| format!("tarea cancelada: {e}"))?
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
