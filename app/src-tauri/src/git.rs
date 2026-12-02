//! Git commands for the UI; routes to local `capy-core::git` or remote `capy-rpc` by `host`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use capy_core::fs::DirWatcher;
use capy_core::git::{self, CommitMode, Hunk, HunkAction, StashAction, StashMode};
use capy_rpc::{RpcRequest, RpcResponse};
use serde_json::Value;
use tauri::State;

use crate::remote::RemotePool;

/// Watches the active repository; `root` remembers which one to avoid re-walking it.
pub struct RepoWatcher {
    pub watcher: Option<DirWatcher>,
    pub root: Mutex<Option<PathBuf>>,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

fn parse_json_response(res: RpcResponse) -> Result<Value, String> {
    match res {
        RpcResponse::Json { json, .. } => serde_json::from_str(&json).map_err(|e| e.to_string()),
        other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
    }
}

#[tauri::command]
pub async fn git_status(dir: String, host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<Value, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => serde_json::to_value(git::status(Path::new(&dir))?).map_err(|e| e.to_string()),
        Some(h) => parse_json_response(remotes.worker(h)?.request(|req| RpcRequest::GitStatus { req, dir })?),
    })
    .await
}

#[tauri::command]
pub fn git_watch(
    root: Option<String>,
    host: Option<String>,
    watcher: State<RepoWatcher>,
    remotes: State<Arc<RemotePool>>,
) {
    if let Some(h) = host.as_deref().filter(|h| !h.is_empty()) {
        if let Ok(worker) = remotes.worker(h) {
            let _ = worker.send(RpcRequest::GitWatch { root });
        }
        return;
    }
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
pub async fn git_diff(
    root: String,
    path: String,
    orig: Option<String>,
    staged: bool,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Value, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => serde_json::to_value(git::diff(Path::new(&root), &path, orig.as_deref(), staged)?).map_err(|e| e.to_string()),
        Some(h) => parse_json_response(
            remotes
                .worker(h)?
                .request(|req| RpcRequest::GitDiff { req, root, path, orig, staged })?,
        ),
    })
    .await
}

#[tauri::command]
pub async fn git_hunk(
    root: String,
    path: String,
    hunk: Hunk,
    action: HunkAction,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<(), String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => git::apply_hunk(Path::new(&root), &path, hunk, action),
        Some(h) => {
            let hunk_json = serde_json::to_string(&hunk).map_err(|e| e.to_string())?;
            let action_json = serde_json::to_string(&action).map_err(|e| e.to_string())?;
            match remotes
                .worker(h)?
                .request(|req| RpcRequest::GitHunk { req, root, path, hunk_json, action_json })?
            {
                RpcResponse::Unit { .. } => Ok(()),
                other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn git_files(
    root: String,
    paths: Vec<String>,
    action: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<(), String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => {
            let root = Path::new(&root);
            match action.as_str() {
                "stage" => git::stage(root, &paths),
                "unstage" => git::unstage(root, &paths),
                "discard" => git::discard(root, &paths),
                "delete" => git::delete_untracked(root, &paths),
                other => Err(format!("acción desconocida: {other}")),
            }
        }
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GitFiles { req, root, paths, action })? {
            RpcResponse::Unit { .. } => Ok(()),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
}

#[tauri::command]
pub async fn git_commit(
    root: String,
    message: String,
    mode: CommitMode,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<String, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => git::commit(Path::new(&root), &message, mode),
        Some(h) => {
            let mode_json = serde_json::to_string(&mode).map_err(|e| e.to_string())?;
            match remotes
                .worker(h)?
                .request(|req| RpcRequest::GitCommit { req, root, message, mode_json })?
            {
                RpcResponse::Text { text, .. } => Ok(text),
                other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn git_head_pushed(root: String, host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<bool, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => Ok(git::head_pushed(Path::new(&root))),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GitHeadPushed { req, root })? {
            RpcResponse::Bool { value, .. } => Ok(value),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
}

#[tauri::command]
pub async fn git_last_message(
    root: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Option<String>, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => Ok(git::last_message(Path::new(&root))),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GitLastMessage { req, root })? {
            RpcResponse::OptText { text, .. } => Ok(text),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
}

#[tauri::command]
pub async fn git_push(root: String, host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<String, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => git::push(Path::new(&root)),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GitPush { req, root })? {
            RpcResponse::Text { text, .. } => Ok(text),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
}

#[tauri::command]
pub async fn git_pull(root: String, host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<String, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => git::pull(Path::new(&root)),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GitPull { req, root })? {
            RpcResponse::Text { text, .. } => Ok(text),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
}

#[tauri::command]
pub async fn git_commit_diff(
    root: String,
    commit: String,
    path: String,
    orig: Option<String>,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Value, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => serde_json::to_value(git::commit_diff(Path::new(&root), &commit, &path, orig.as_deref())?).map_err(|e| e.to_string()),
        Some(h) => parse_json_response(
            remotes
                .worker(h)?
                .request(|req| RpcRequest::GitCommitDiff { req, root, commit, path, orig })?,
        ),
    })
    .await
}

#[tauri::command]
pub async fn git_stash_list(root: String, host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<Value, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => serde_json::to_value(git::stash_list(Path::new(&root))?).map_err(|e| e.to_string()),
        Some(h) => parse_json_response(remotes.worker(h)?.request(|req| RpcRequest::GitStashList { req, root })?),
    })
    .await
}

#[tauri::command]
pub async fn git_stash_push(
    root: String,
    mode: StashMode,
    message: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<(), String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => git::stash_push(Path::new(&root), mode, &message),
        Some(h) => {
            let mode_json = serde_json::to_string(&mode).map_err(|e| e.to_string())?;
            match remotes
                .worker(h)?
                .request(|req| RpcRequest::GitStashPush { req, root, mode_json, message })?
            {
                RpcResponse::Unit { .. } => Ok(()),
                other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn git_stash_action(
    root: String,
    index: u32,
    action: StashAction,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<(), String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => git::stash_action(Path::new(&root), index, action),
        Some(h) => {
            let action_json = serde_json::to_string(&action).map_err(|e| e.to_string())?;
            match remotes
                .worker(h)?
                .request(|req| RpcRequest::GitStashAction { req, root, index, action_json })?
            {
                RpcResponse::Unit { .. } => Ok(()),
                other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn git_stash_clear(root: String, host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<(), String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => git::stash_clear(Path::new(&root)),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GitStashClear { req, root })? {
            RpcResponse::Unit { .. } => Ok(()),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
}

#[tauri::command]
pub async fn git_log(
    root: String,
    branch: String,
    query: String,
    skip: u32,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Value, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => serde_json::to_value(git::log(Path::new(&root), &branch, &query, skip)?).map_err(|e| e.to_string()),
        Some(h) => parse_json_response(
            remotes
                .worker(h)?
                .request(|req| RpcRequest::GitLog { req, root, branch, query, skip })?,
        ),
    })
    .await
}

#[tauri::command]
pub async fn git_branches(root: String, host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<Vec<String>, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => git::branches(Path::new(&root)),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GitBranches { req, root })? {
            RpcResponse::Strings { items, .. } => Ok(items),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
}

#[tauri::command]
pub async fn git_commit_files(
    root: String,
    commit: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Value, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => serde_json::to_value(git::commit_files(Path::new(&root), &commit)?).map_err(|e| e.to_string()),
        Some(h) => parse_json_response(
            remotes
                .worker(h)?
                .request(|req| RpcRequest::GitCommitFiles { req, root, commit })?,
        ),
    })
    .await
}

const PR_STATES: [&str; 4] = ["open", "closed", "merged", "all"];
const PR_FIELDS: &str = "number,title,author,state,isDraft,headRefName,updatedAt,url";

fn gh_available() -> bool {
    Command::new("gh").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

#[tauri::command]
pub async fn gh_available_cmd(host: Option<String>, remotes: State<'_, Arc<RemotePool>>) -> Result<bool, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => Ok(gh_available()),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GhAvailable { req })? {
            RpcResponse::Bool { value, .. } => Ok(value),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
}

/// `null` when `gh` is not installed, so the UI can show the `no gh` badge.
#[tauri::command]
pub async fn gh_prs(
    root: String,
    state: String,
    query: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Option<Value>, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => {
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
        }
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GhPrs { req, root, state, query })? {
            RpcResponse::OptText { text: None, .. } => Ok(None),
            RpcResponse::OptText { text: Some(raw), .. } => serde_json::from_str(&raw).map(Some).map_err(|e| e.to_string()),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
}

#[tauri::command]
pub async fn gh_pr_checkout(
    root: String,
    number: u32,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<(), String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => {
            let out = Command::new("gh")
                .current_dir(&root)
                .env("GH_PROMPT_DISABLED", "1")
                .stdin(Stdio::null())
                .args(["pr", "checkout", &number.to_string()])
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        }
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::GhPrCheckout { req, root, number })? {
            RpcResponse::Unit { .. } => Ok(()),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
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
