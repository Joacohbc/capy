//! JSON dispatch over [`crate::host_commands!`], for transports without Tauri (`capy-web`), plus
//! the list the contract test checks the UI's `invoke("…")` calls against.

use serde_json::Value;

use crate::state::HostState;
use crate::Channel;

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
    /// Takes a [`Channel`] argument the UI passes under this name.
    pub stream: Option<&'static str>,
}

/// Commands that stay in `app/src-tauri` because they only make sense on the desktop: windows and
/// updates, SSH (askpass, `ControlMaster`), notes, local apps and fonts, desktop notifications and
/// the desktop clipboard (`term_paste_image`).
pub const DESKTOP_ONLY: &[&str] = &[
    "app_icon_apply", "app_restart", "bench_config", "bench_mark", "board_close", "board_file", "board_open", "board_ping", "board_place", "board_theme",
    "browser_agent_allow", "browser_close", "browser_copy", "browser_dialog", "browser_files", "browser_frame", "browser_go", "browser_hide", "browser_hide_all", "browser_input", "browser_list", "browser_navigate", "browser_open", "browser_reload", "browser_resize", "browser_sign_in",
    "font_list", "notice_add", "notify_desktop",
    "note_archive_bytes", "note_asset_bytes", "note_checkpoint", "note_clear_staging_draft", "note_close", "note_create", "note_discard_cached", "note_discard_staged", "note_draft", "note_draft_asset_read", "note_draft_asset_save", "note_draft_read", "note_export_prompt", "note_gc",
    "note_history", "note_inspect", "note_jump", "note_media_bytes", "note_open", "note_save", "note_stage_bytes", "note_stage_file",
    "open_in_vscode", "open_path", "open_url", "pet_control_reply", "question_answer", "ui_control_reply", "ssh_askpass_reply", "ssh_config_hosts",
    "ssh_connect", "ssh_disconnect", "ssh_reconnect", "term_paste_image", "update_check", "update_install", "web_browsers", "web_launch", "web_serve_code", "web_serve_open", "web_serve_start", "web_serve_status", "web_serve_stop", "web_access_detect", "web_tunnel_start", "web_tunnel_status", "web_tunnel_stop", "web_cloudflare_setup", "web_cloudflare_config_get", "web_cloudflare_config_set", "port_expose_list", "port_expose_start", "port_expose_stop",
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

macro_rules! stream_name {
    () => { None };
    ($ch:ident) => { Some(stringify!($ch)) };
}

macro_rules! registry {
    ($( $kind:ident fn $name:ident ( $($arg:ident : $ty:ty),* $(,)? ) $(stream $ch:ident)? -> $ok:ty, $err:ty; )*) => {
        /// Every shared command.
        pub const REGISTRY: &[CommandInfo] = &[
            $( CommandInfo { name: stringify!($name), ordered: is_kind!($kind, ordered), bytes: is_kind!($kind, bytes), stream: stream_name!($($ch)?) }, )*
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
        /// `open` turns the value the UI sent for a `stream` argument into a [`Channel`].
        pub fn dispatch(st: &HostState, name: &str, args: Value, open: &dyn Fn(&Value) -> Result<Channel, String>) -> Result<Reply, Value> {
            let args = if args.is_null() { Value::Object(Default::default()) } else { args };
            match name {
                $(
                    stringify!($name) => {
                        #[allow(unused_variables)]
                        let parsed = <args::$name::Args as serde::Deserialize>::deserialize(&args)
                            .map_err(|e| Value::String(format!("argumentos inválidos para {}: {e}", stringify!($name))))?;
                        $( let $ch = open(args.get(stringify!($ch)).unwrap_or(&Value::Null)).map_err(Value::String)?; )?
                        let result: Result<$ok, $err> = crate::cmd::$name(st, $( parsed.$arg, )* $( $ch )?);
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
