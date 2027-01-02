//! The commands the UI calls, declared once and served by every transport (D42).
//!
//! [`host_commands!`] is the single list of commands that work the same on the desktop (Tauri)
//! and in the browser (`capy-web`). Each transport expands it with its own generator: the
//! desktop turns every entry into a `#[tauri::command]`, [`registry`] into a JSON dispatcher.
//! Bodies live in [`cmd`] and only adapt arguments: the logic stays in `capy-core`/`capy-rpc`.
//! Commands that only make sense on the desktop (windows, updates, SSH, notes, local apps) stay
//! in `app/src-tauri` and are named in [`registry::DESKTOP_ONLY`].

mod channel;
pub mod cmd;
pub mod daemon;
pub mod plugins;
pub mod registry;
pub mod state;
pub mod upload;

pub use registry::{dispatch, is_shared, CommandInfo, Reply, REGISTRY};
pub use channel::Channel;
pub use state::{HostState, HostWorkspaces, RemoteHosts, RepoWatcher, SharedWatcher};

/// Types named in [`host_commands!`], reachable from any crate that expands it.
pub mod re {
    pub use capy_core::backups::Turn;
    pub use capy_core::agent_files::AgentFile;
    pub use capy_core::files::{ReadError, TextFile, Version, WriteOutcome};
    pub use capy_core::fs::Listing;
    pub use capy_core::index::Results as IndexResults;
    pub use capy_core::gh::{GithubMarkdown, PrInfo, PullRequest};
    pub use capy_core::git::{Commit, CommitFile, CommitMode, CompareSummary, Diff, DiffTarget, FileAction, Hunk, HunkAction, Stash, StashAction, StashMode, Status, Worktree};
    pub use capy_core::search::Options as SearchOptions;
    pub use capy_core::space_memory::{Chat, Cleared, Near, Open, Room, Contents as MemoryContents, Docs as ProjectDocs, Shown as MemoryShown, Version as MemoryVersion, Space as MemorySpace, Texts as MemoryTexts};
    pub use capy_core::space_state::{SaveOutcome, StoredSpace};
    pub use capy_core::push::Subscription;
    pub use capy_core::browser::{Input as BrowserInput, Size as BrowserSize};
    pub use capy_core::screens::Screen;
    pub use capy_core::web_devices::Device as WebDevice;
    pub use capy_proto::{AgentReport, AgentSpec, SavedSessionInfo, SessionId, SessionInfo};
    pub use capy_core::exec::ExecResult;
    pub use capy_core::handoff::Summary as HandoffSummary;
    pub use capy_core::sysinfo::{Port, Snapshot};
    pub use crate::cmd::{Asker, Delivery, NoticeList, OpenedMemory, PanelBrowser, SpaceEvents, TasksProgress};
    pub use crate::plugins::{PluginInfo, WatchSpec};
    pub use serde_json::Value;
}

/// Calls `$generator! { … }` with every shared command, one per line:
/// `<kind> fn <name>(<arg>: <type>, …) [stream <arg>] -> <ok type>, <error type>;`
///
/// `stream <arg>` adds a last argument, a [`Channel`] the command keeps to push events to the UI
/// (terminal output, search results); the UI passes it under that name.
///
/// `kind` is `json` (the result travels as JSON), `bytes` (a `Vec<u8>` sent as a raw binary
/// response, never base64), `ordered` (JSON, but each client's calls must run in the order sent:
/// watch sets, backups, config edits, terminal input. Keep them quick: they run in place) or
/// `ordered_async` (for what waits, like opening a browser: in `capy-web` in the order sent among
/// themselves, without holding the `ordered` ones; the desktop runs them off its main thread).
/// The body is `capy_host::cmd::<name>(&HostState, args…)`; a mismatch does not compile.
/// The error type must implement `From<String>` (a transport failure becomes one).
#[macro_export]
macro_rules! host_commands {
    ($generator:ident) => {
        $generator! {
            // Explorer
            json fn fs_list(path: String, host: Option<String>) -> $crate::re::Listing, String;
            json fn fs_create(parent: String, relative: String, dir: bool, host: Option<String>) -> String, String;
            json fn fs_rename(path: String, new_name: String, host: Option<String>) -> String, String;
            json fn fs_trash(path: String, host: Option<String>) -> (), String;
            ordered fn fs_watch(dirs: Vec<String>, host: Option<String>) -> (), String;
            // Theme and config
            json fn theme_load(value: String) -> $crate::re::Value, String;
            json fn theme_list() -> Vec<String>, String;
            ordered fn config_set_key(name: String, key: String, value: $crate::re::Value) -> (), String;
            // Editor and viewers
            json fn file_read(path: String, host: Option<String>) -> $crate::re::TextFile, $crate::re::ReadError;
            json fn file_write(path: String, text: String, expected: Option<$crate::re::Version>, force: bool, host: Option<String>) -> $crate::re::WriteOutcome, String;
            json fn file_version(path: String, host: Option<String>) -> Option<$crate::re::Version>, String;
            ordered fn file_watch(paths: Vec<String>, host: Option<String>) -> (), String;
            bytes fn file_bytes(path: String, host: Option<String>) -> Vec<u8>, String;
            ordered fn backup_write(key: String, json: String, turn: Option<$crate::re::Turn>) -> (), String;
            json fn backup_read(key: String) -> Option<String>, String;
            ordered fn backup_delete(key: String, turn: Option<$crate::re::Turn>) -> (), String;
            json fn backup_keys() -> Vec<String>, String;
            json fn index_search(root: String, query: String, host: Option<String>) -> $crate::re::IndexResults, String;
            json fn index_invalidate(host: Option<String>) -> (), String;
            // App state, config and the layout of each Space on its host (D41)
            json fn app_info() -> $crate::re::Value, String;
            ordered fn state_load(name: String) -> Option<String>, String;
            ordered fn state_save(name: String, json: String) -> (), String;
            json fn config_read(name: String) -> Option<String>, String;
            json fn config_dir_path() -> String, String;
            json fn space_state_list(host: Option<String>) -> Vec<$crate::re::StoredSpace>, String;
            json fn space_state_load(id: String, host: Option<String>) -> Option<$crate::re::StoredSpace>, String;
            json fn space_state_save(id: String, base_rev: u64, json: String, host: Option<String>) -> $crate::re::SaveOutcome, String;
            json fn space_state_delete(id: String, host: Option<String>) -> (), String;
            json fn space_memory_open(space: $crate::re::MemorySpace, texts: $crate::re::MemoryTexts) -> $crate::re::OpenedMemory, String;
            json fn space_memory_file(space: $crate::re::MemorySpace, texts: $crate::re::MemoryTexts, kind: String, what: String) -> String, String;
            json fn space_memory_contents(space: $crate::re::MemorySpace) -> $crate::re::MemoryContents, String;
            json fn space_memory_show(space: $crate::re::MemorySpace, kind: String, name: String, archived: bool) -> $crate::re::MemoryShown, String;
            bytes fn space_memory_picture(space: $crate::re::MemorySpace, topic: String, name: String, archived: bool) -> Vec<u8>, String;
            json fn space_memory_archive(space: $crate::re::MemorySpace, kind: String, name: String, restore: bool) -> (), String;
            json fn space_memory_delete(space: $crate::re::MemorySpace, kind: String, name: String, archived: bool, undo: bool) -> (), String;
            json fn space_memory_versions(space: $crate::re::MemorySpace, kind: String, name: String) -> Vec<$crate::re::MemoryVersion>, String;
            json fn space_memory_version(space: $crate::re::MemorySpace, kind: String, name: String, commit: String) -> String, String;
            json fn space_memory_go_back(space: $crate::re::MemorySpace, kind: String, name: String, commit: String) -> (), String;
            json fn space_memory_to_repo(space: $crate::re::MemorySpace, topic: String, folder: String) -> String, String;
            json fn project_docs(folders: Vec<String>) -> Vec<$crate::re::ProjectDocs>, String;
            json fn space_events(space: $crate::re::MemorySpace) -> $crate::re::SpaceEvents, String;
            json fn tasks_progress() -> $crate::re::TasksProgress, String;
            json fn web_devices_list() -> Vec<$crate::re::WebDevice>, String;
            json fn web_device_revoke(id: String) -> (), String;
            json fn web_devices_revoke_all() -> (), String;
            json fn web_devices_days() -> u32, String;
            json fn web_devices_set_days(days: u32) -> (), String;
            json fn web_push_key() -> String, String;
            json fn web_push_subscribe(subscription: Option<$crate::re::Subscription>) -> (), String;
            json fn web_push_test(title: String) -> (), String;
            ordered fn screen_tell(screen: $crate::re::Screen) -> (), String;
            json fn question_answer(asker: $crate::re::Asker, text: String, enter: bool, again: bool) -> $crate::re::Delivery, String;
            json fn notices_list() -> $crate::re::NoticeList, String;
            json fn notices_clear() -> (), String;
            json fn board_file(path: String, line: Option<u32>, end: Option<u32>, folder: String) -> serde_json::Map<String, serde_json::Value>, String;
            json fn chat_read() -> $crate::re::Chat, String;
            json fn chat_say(room: $crate::re::Room, text: String, files: Vec<String>, names: Vec<$crate::re::Near>) -> (), String;
            json fn chat_see(conversation: String, number: u64) -> (), String;
            json fn chat_clear(rooms: Vec<$crate::re::Cleared>) -> (), String;
            json fn chat_lead(space: String, who: Option<$crate::re::Open>) -> (), String;
            // Search
            ordered fn search_start(id: u64, root: String, query: String, options: $crate::re::SearchOptions, host: Option<String>) stream events -> (), String;
            ordered fn search_cancel(host: Option<String>) -> (), String;
            // Git and GitHub
            json fn git_status(dir: String, host: Option<String>) -> Option<$crate::re::Status>, String;
            json fn git_discover(dir: String, max_depth: u32, host: Option<String>) -> Vec<String>, String;
            json fn git_worktrees(root: String, host: Option<String>) -> Vec<$crate::re::Worktree>, String;
            json fn git_diff(root: String, path: String, orig: Option<String>, staged: bool, host: Option<String>) -> $crate::re::Diff, String;
            json fn git_hunk(root: String, path: String, hunk: $crate::re::Hunk, action: $crate::re::HunkAction, host: Option<String>) -> (), String;
            json fn git_files(root: String, paths: Vec<String>, action: $crate::re::FileAction, host: Option<String>) -> (), String;
            json fn git_commit(root: String, message: String, mode: $crate::re::CommitMode, host: Option<String>) -> String, String;
            json fn git_head_pushed(root: String, host: Option<String>) -> bool, String;
            json fn git_last_message(root: String, host: Option<String>) -> Option<String>, String;
            json fn git_push(root: String, host: Option<String>) -> String, String;
            json fn git_pull(root: String, host: Option<String>) -> String, String;
            json fn git_commit_diff(root: String, commit: String, path: String, orig: Option<String>, host: Option<String>) -> $crate::re::Diff, String;
            json fn git_stash_list(root: String, host: Option<String>) -> Vec<$crate::re::Stash>, String;
            json fn git_stash_push(root: String, mode: $crate::re::StashMode, message: String, host: Option<String>) -> (), String;
            json fn git_stash_action(root: String, index: u32, action: $crate::re::StashAction, host: Option<String>) -> (), String;
            json fn git_stash_clear(root: String, host: Option<String>) -> (), String;
            json fn git_log(root: String, branch: String, query: String, skip: u32, host: Option<String>) -> Vec<$crate::re::Commit>, String;
            json fn git_branches(root: String, host: Option<String>) -> Vec<String>, String;
            json fn git_refs(root: String, host: Option<String>) -> Vec<String>, String;
            json fn git_commit_files(root: String, commit: String, host: Option<String>) -> Vec<$crate::re::CommitFile>, String;
            json fn git_compare_files(root: String, base: String, head: String, three_dot: bool, host: Option<String>) -> $crate::re::CompareSummary, String;
            json fn git_compare_diff(root: String, base: String, head: String, path: String, orig: Option<String>, three_dot: bool, host: Option<String>) -> $crate::re::Diff, String;
            json fn git_compare_diff_batch(root: String, base: String, head: String, files: Vec<$crate::re::DiffTarget>, three_dot: bool, host: Option<String>) -> Vec<$crate::re::Diff>, String;
            json fn gh_available_cmd(host: Option<String>) -> bool, String;
            json fn gh_prs(root: String, state: String, query: String, host: Option<String>) -> Option<Vec<$crate::re::PullRequest>>, String;
            json fn gh_pr_checkout(root: String, number: u32, host: Option<String>) -> (), String;
            json fn gh_pr_info(root: String, number: u32, host: Option<String>) -> $crate::re::PrInfo, String;
            json fn gh_pr_fetch(root: String, number: u32, url: String, base_oid: String, head_oid: String, host: Option<String>) -> (), String;
            ordered fn git_watch(roots: Vec<String>, host: Option<String>) -> (), String;
            json fn gh_render_markdown(text: String, path: Option<String>, host: Option<String>) -> $crate::re::GithubMarkdown, String;
            // Terminals and agents (each client's input, resizes and selection stay in order)
            json fn term_spawn(host: Option<String>, cwd: Option<String>, argv: Option<Vec<String>>, restore_from: Option<$crate::re::SessionId>, cols: u16, rows: u16) stream events -> $crate::re::SessionInfo, String;
            json fn term_attach(host: Option<String>, id: $crate::re::SessionId) stream events -> $crate::re::SessionInfo, String;
            ordered fn term_detach(host: Option<String>, id: $crate::re::SessionId) -> (), String;
            ordered fn term_kill(host: Option<String>, id: $crate::re::SessionId) -> (), String;
            ordered fn term_input(host: Option<String>, id: $crate::re::SessionId, data: String) -> (), String;
            ordered fn term_resize(host: Option<String>, id: $crate::re::SessionId, cols: u16, rows: u16) -> (), String;
            ordered fn term_scroll(host: Option<String>, id: $crate::re::SessionId, lines: i32) -> (), String;
            ordered fn term_select(host: Option<String>, id: $crate::re::SessionId, action: String, col: u16, row: u16) -> (), String;
            bytes fn term_frame(host: Option<String>, id: $crate::re::SessionId, full: bool) -> Vec<u8>, String;
            json fn term_selection_text(host: Option<String>, id: $crate::re::SessionId) -> Option<String>, String;
            json fn term_list(host: Option<String>) -> Vec<$crate::re::SessionInfo>, String;
            json fn term_cwd(host: Option<String>, id: $crate::re::SessionId) -> Option<String>, String;
            json fn term_saved_session(host: Option<String>, id: $crate::re::SessionId) -> Option<$crate::re::SavedSessionInfo>, String;
            ordered fn term_clear_saved_session(host: Option<String>, id: $crate::re::SessionId) -> (), String;
            json fn term_clear_recovery(host: Option<String>) -> u64, String;
            ordered fn agents_listen() stream events -> (), String;
            ordered fn agents_set(agents: Vec<$crate::re::AgentSpec>) -> (), String;
            json fn agent_explain(host: Option<String>, id: $crate::re::SessionId) -> Option<$crate::re::AgentReport>, String;
            json fn plugins_list() -> Vec<$crate::re::PluginInfo>, String;
            json fn plugin_exec(id: String, argv: Vec<String>, cwd: Option<String>, host: Option<String>) -> $crate::re::ExecResult, String;
            json fn sys_snapshot(id: String, host: Option<String>) -> $crate::re::Snapshot, String;
            json fn sys_ports(id: String, host: Option<String>) -> Vec<$crate::re::Port>, String;
            ordered fn plugin_watch(id: String, key: String, spec: $crate::re::WatchSpec, host: Option<String>) -> (), String;
            ordered fn plugin_unwatch(id: String, key: String, host: Option<String>) -> (), String;
            json fn handoff_summary(host: Option<String>, cwd: String) -> $crate::re::HandoffSummary, String;
            json fn programs_installed(host: Option<String>, names: Vec<String>) -> Vec<String>, String;
            json fn agent_files(root: String, host: Option<String>) -> Vec<$crate::re::AgentFile>, String;
            // Browser panels
            json fn browser_list() -> Vec<$crate::re::PanelBrowser>, String;
            ordered_async fn browser_open(panel: String, browser: String, profile: String, url: String, viewer: String, size: $crate::re::BrowserSize) stream events -> (), String;
            ordered fn browser_hide(panel: String, viewer: String) -> (), String;
            ordered fn browser_hide_all() -> (), String;
            ordered_async fn browser_close(panel: String) -> (), String;
            ordered fn browser_resize(panel: String, size: $crate::re::BrowserSize) -> (), String;
            ordered fn browser_input(panel: String, input: $crate::re::BrowserInput) -> (), String;
            bytes fn browser_frame(panel: String) -> Vec<u8>, String;
            ordered fn browser_navigate(panel: String, url: String) -> (), String;
            ordered fn browser_reload(panel: String) -> (), String;
            ordered_async fn browser_go(panel: String, step: i64) -> (), String;
            json fn browser_copy(panel: String) -> String, String;
            json fn browser_files(panel: String, request: u64, paths: Vec<String>) -> (), String;
            ordered fn browser_dialog(panel: String, accept: bool) -> (), String;
        }
    };
}
