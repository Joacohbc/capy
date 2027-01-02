//! Git and `gh` for the Git panel, on this machine or the Space's SSH host.

use std::path::{Path, PathBuf};

use capy_core::gh::{self, GithubMarkdown, PrInfo, PullRequest};
use capy_core::git::{self, Commit, CommitFile, CommitMode, CompareSummary, Diff, DiffTarget, FileAction, Hunk, HunkAction, Stash, StashAction, StashMode, Status, Worktree};
use capy_rpc::RpcRequest;

use crate::state::{lock, remote_host, HostState};

pub fn git_status(st: &HostState, dir: String, host: Option<String>) -> Result<Option<Status>, String> {
    st.workspaces.run(host, move |w| w.git_status(dir))
}

pub fn git_discover(st: &HostState, dir: String, max_depth: u32, host: Option<String>) -> Result<Vec<String>, String> {
    st.workspaces.run(host, move |w| w.git_discover(dir, max_depth))
}

pub fn git_worktrees(st: &HostState, root: String, host: Option<String>) -> Result<Vec<Worktree>, String> {
    st.workspaces.run(host, move |w| w.git_worktrees(root))
}

pub fn git_diff(st: &HostState, root: String, path: String, orig: Option<String>, staged: bool, host: Option<String>) -> Result<Diff, String> {
    st.workspaces.run(host, move |w| w.git_diff(root, path, orig, staged))
}

pub fn git_hunk(st: &HostState, root: String, path: String, hunk: Hunk, action: HunkAction, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.git_hunk(root, path, hunk, action))
}

pub fn git_files(st: &HostState, root: String, paths: Vec<String>, action: FileAction, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.git_files(root, paths, action))
}

pub fn git_commit(st: &HostState, root: String, message: String, mode: CommitMode, host: Option<String>) -> Result<String, String> {
    st.workspaces.run(host, move |w| w.git_commit(root, message, mode))
}

pub fn git_head_pushed(st: &HostState, root: String, host: Option<String>) -> Result<bool, String> {
    st.workspaces.run(host, move |w| w.git_head_pushed(root))
}

pub fn git_last_message(st: &HostState, root: String, host: Option<String>) -> Result<Option<String>, String> {
    st.workspaces.run(host, move |w| w.git_last_message(root))
}

pub fn git_push(st: &HostState, root: String, host: Option<String>) -> Result<String, String> {
    st.workspaces.run(host, move |w| w.git_push(root))
}

pub fn git_pull(st: &HostState, root: String, host: Option<String>) -> Result<String, String> {
    st.workspaces.run(host, move |w| w.git_pull(root))
}

pub fn git_commit_diff(st: &HostState, root: String, commit: String, path: String, orig: Option<String>, host: Option<String>) -> Result<Diff, String> {
    st.workspaces.run(host, move |w| w.git_commit_diff(root, commit, path, orig))
}

pub fn git_stash_list(st: &HostState, root: String, host: Option<String>) -> Result<Vec<Stash>, String> {
    st.workspaces.run(host, move |w| w.git_stash_list(root))
}

pub fn git_stash_push(st: &HostState, root: String, mode: StashMode, message: String, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.git_stash_push(root, mode, message))
}

pub fn git_stash_action(st: &HostState, root: String, index: u32, action: StashAction, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.git_stash_action(root, index, action))
}

pub fn git_stash_clear(st: &HostState, root: String, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.git_stash_clear(root))
}

pub fn git_log(st: &HostState, root: String, branch: String, query: String, skip: u32, host: Option<String>) -> Result<Vec<Commit>, String> {
    st.workspaces.run(host, move |w| w.git_log(root, branch, query, skip))
}

pub fn git_branches(st: &HostState, root: String, host: Option<String>) -> Result<Vec<String>, String> {
    st.workspaces.run(host, move |w| w.git_branches(root))
}

pub fn git_refs(st: &HostState, root: String, host: Option<String>) -> Result<Vec<String>, String> {
    st.workspaces.run(host, move |w| w.git_refs(root))
}

pub fn git_commit_files(st: &HostState, root: String, commit: String, host: Option<String>) -> Result<Vec<CommitFile>, String> {
    st.workspaces.run(host, move |w| w.git_commit_files(root, commit))
}

pub fn git_compare_files(st: &HostState, root: String, base: String, head: String, three_dot: bool, host: Option<String>) -> Result<CompareSummary, String> {
    st.workspaces.run(host, move |w| w.git_compare_files(root, base, head, three_dot))
}

pub fn git_compare_diff(st: &HostState, root: String, base: String, head: String, path: String, orig: Option<String>, three_dot: bool, host: Option<String>) -> Result<Diff, String> {
    st.workspaces.run(host, move |w| w.git_compare_diff(root, base, head, path, orig, three_dot))
}

pub fn git_compare_diff_batch(st: &HostState, root: String, base: String, head: String, files: Vec<DiffTarget>, three_dot: bool, host: Option<String>) -> Result<Vec<Diff>, String> {
    st.workspaces.run(host, move |w| w.git_compare_diff_batch(root, base, head, files, three_dot))
}

pub fn gh_available_cmd(st: &HostState, host: Option<String>) -> Result<bool, String> {
    st.workspaces.run(host, move |w| w.gh_available())
}

pub fn gh_prs(st: &HostState, root: String, state: String, query: String, host: Option<String>) -> Result<Option<Vec<PullRequest>>, String> {
    st.workspaces.run(host, move |w| w.gh_prs(root, state, query))
}

pub fn gh_pr_checkout(st: &HostState, root: String, number: u32, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.gh_pr_checkout(root, number))
}

pub fn gh_pr_info(st: &HostState, root: String, number: u32, host: Option<String>) -> Result<PrInfo, String> {
    st.workspaces.run(host, move |w| w.gh_pr_info(root, number))
}

pub fn gh_pr_fetch(st: &HostState, root: String, number: u32, url: String, base_oid: String, head_oid: String, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.gh_pr_fetch(root, number, url, base_oid, head_oid))
}

/// Watches the active repositories (`git-changed`); on an SSH host its worker does.
pub fn git_watch(st: &HostState, roots: Vec<String>, host: Option<String>) -> Result<(), String> {
    if let Some(h) = remote_host(host.as_deref()) {
        let _ = st.workspaces.send(h, RpcRequest::GitWatch { roots });
        return Ok(());
    }
    let next: Vec<PathBuf> = roots.into_iter().map(PathBuf::from).collect();
    let mut current = lock(&st.repo_watcher.roots);
    if current.get(&*st.client) != Some(&next) || (!next.is_empty() && !st.repo_watcher.watch.is_watching()) {
        st.repo_watcher.watch.set(&st.client, git::watch_dirs_many(&next));
        current.insert(st.client.to_string(), next);
    }
    Ok(())
}

/// GitHub-flavored Markdown through `gh`; links resolve against the repository of `path` when it
/// is on this machine.
pub fn gh_render_markdown(_st: &HostState, text: String, path: Option<String>, host: Option<String>) -> Result<GithubMarkdown, String> {
    let context = if remote_host(host.as_deref()).is_none() { path.as_deref().and_then(|p| gh::detect_github_context(Path::new(p))) } else { None };
    gh::render_markdown(&text, context.as_deref())
}
