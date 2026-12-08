//! The commands the UI calls, declared once and served by every transport (D42).
//!
//! [`host_commands!`] is the single list of commands that work the same on the desktop (Tauri)
//! and in the browser (`capy-web`). Each transport expands it with its own generator: the
//! desktop turns every entry into a `#[tauri::command]`, [`registry`] into a JSON dispatcher.
//! Bodies live in [`cmd`] and only adapt arguments: the logic stays in `capy-core`/`capy-rpc`.
//! Commands that only make sense on the desktop (windows, updates, SSH, notes, local apps) stay
//! in `app/src-tauri` and are named in [`registry::DESKTOP_ONLY`].

pub mod cmd;
pub mod registry;
pub mod state;

pub use registry::{dispatch, is_shared, CommandInfo, Reply, REGISTRY};
pub use state::{HostState, HostWorkspaces, RemoteHosts};

/// Types named in [`host_commands!`], reachable from any crate that expands it.
pub mod re {
    pub use capy_core::files::{ReadError, TextFile, Version, WriteOutcome};
    pub use capy_core::fs::Listing;
    pub use capy_core::index::Results as IndexResults;
    pub use serde_json::Value;
}

/// Calls `$generator! { … }` with every shared command, one per line:
/// `<kind> fn <name>(<arg>: <type>, …) -> <ok type>, <error type>;`
///
/// `kind` is `json` (the result travels as JSON), `bytes` (a `Vec<u8>` sent as a raw binary
/// response, never base64) or `ordered` (JSON, but each client's calls must run in the order sent:
/// watch sets, backups, config edits, terminal input. Keep them quick: they run in place).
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
            ordered fn backup_write(key: String, json: String) -> (), String;
            json fn backup_read(key: String) -> Option<String>, String;
            ordered fn backup_delete(key: String) -> (), String;
            json fn backup_keys() -> Vec<String>, String;
            json fn index_search(root: String, query: String, host: Option<String>) -> $crate::re::IndexResults, String;
            json fn index_invalidate(host: Option<String>) -> (), String;
        }
    };
}
