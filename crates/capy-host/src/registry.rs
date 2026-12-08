//! JSON dispatch over [`crate::host_commands!`], for transports without Tauri (`capy-web`), plus
//! the list the contract test checks the UI's `invoke("…")` calls against.

use serde_json::Value;

use crate::state::HostState;

/// What a command returns: JSON, or raw bytes the transport sends as a binary frame.
#[derive(Debug, PartialEq)]
pub enum Reply {
    Json(Value),
    Bytes(Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandInfo {
    pub name: &'static str,
    /// Each client's calls to it must run in the order they were sent (terminal input).
    pub ordered: bool,
    pub bytes: bool,
}

/// Commands that stay in `app/src-tauri` because they only make sense on the desktop: windows and
/// updates, SSH (askpass, `ControlMaster`), notes, local apps and fonts, desktop notifications.
pub const DESKTOP_ONLY: &[&str] = &[
    "app_icon_apply", "app_restart", "bench_config", "bench_mark", "font_list", "notify_desktop",
    "note_checkpoint", "note_close", "note_create", "note_draft", "note_export_prompt", "note_gc",
    "note_history", "note_jump", "note_open", "note_save", "note_stage_bytes", "note_stage_file",
    "open_in_vscode", "open_path", "open_url", "pet_control_reply", "ssh_askpass_reply", "ssh_config_hosts",
    "ssh_connect", "ssh_disconnect", "ssh_reconnect", "update_check", "update_install", "web_browsers", "web_launch",
];

/// Commands the UI still reaches only through `app/src-tauri`, until they move here. Must end empty.
pub const PENDING: &[&str] = &[
    "agents_listen", "agents_set", "app_info", "config_dir_path", "config_read",
    "gh_available_cmd", "gh_pr_checkout", "gh_pr_fetch", "gh_pr_info", "gh_prs", "gh_render_markdown",
    "git_branches", "git_commit", "git_commit_diff", "git_commit_files", "git_compare_diff", "git_compare_diff_batch",
    "git_compare_files", "git_diff", "git_discover", "git_files", "git_head_pushed", "git_hunk", "git_last_message",
    "git_log", "git_pull", "git_push", "git_refs", "git_stash_action", "git_stash_clear", "git_stash_list",
    "git_stash_push", "git_status", "git_watch", "git_worktrees",
    "plugin_exec", "plugin_unwatch", "plugin_watch", "plugins_list", "search_cancel", "search_start",
    "space_state_delete", "space_state_list", "space_state_load", "space_state_save", "state_load", "state_save",
    "sys_ports", "sys_snapshot",
    "term_attach", "term_clear_recovery", "term_clear_saved_session", "term_cwd", "term_detach", "term_frame",
    "term_input", "term_kill", "term_list", "term_paste_image", "term_resize", "term_saved_session", "term_scroll",
    "term_select", "term_selection_text", "term_spawn",
];

macro_rules! is_kind {
    (ordered, ordered) => { true };
    (bytes, bytes) => { true };
    ($kind:ident, $want:ident) => { false };
}

macro_rules! reply {
    (bytes, $value:expr) => { Reply::Bytes($value) };
    ($kind:ident, $value:expr) => { Reply::Json(serde_json::to_value($value).unwrap_or(Value::Null)) };
}

macro_rules! registry {
    ($( $kind:ident fn $name:ident ( $($arg:ident : $ty:ty),* $(,)? ) -> $ok:ty, $err:ty; )*) => {
        /// Every shared command.
        pub const REGISTRY: &[CommandInfo] = &[
            $( CommandInfo { name: stringify!($name), ordered: is_kind!($kind, ordered), bytes: is_kind!($kind, bytes) }, )*
        ];

        /// One argument struct per command, named after it (`args::fs_list::Args`).
        #[allow(non_snake_case, non_camel_case_types)]
        mod args {
            $(
                pub mod $name {
                    #[derive(serde::Deserialize)]
                    #[serde(rename_all = "camelCase")]
                    #[allow(dead_code)]
                    pub struct Args { $( pub $arg: $ty, )* }
                }
            )*
        }

        /// Runs `name` with its arguments as the UI sends them (`camelCase` keys). An unknown
        /// command, bad arguments and the command's own error all come back as `Err` JSON.
        pub fn dispatch(st: &HostState, name: &str, args: Value) -> Result<Reply, Value> {
            let args = if args.is_null() { Value::Object(Default::default()) } else { args };
            match name {
                $(
                    stringify!($name) => {
                        #[allow(unused_variables)]
                        let parsed: args::$name::Args = serde_json::from_value(args)
                            .map_err(|e| Value::String(format!("argumentos inválidos para {}: {e}", stringify!($name))))?;
                        let result: Result<$ok, $err> = crate::cmd::$name(st, $( parsed.$arg ),*);
                        match result {
                            Ok(value) => Ok(reply!($kind, value)),
                            Err(e) => Err(serde_json::to_value(e).unwrap_or(Value::Null)),
                        }
                    }
                )*
                other => Err(Value::String(format!("comando desconocido: {other}"))),
            }
        }
    };
}

crate::host_commands!(registry);

pub fn is_shared(name: &str) -> bool {
    REGISTRY.iter().any(|c| c.name == name)
}
