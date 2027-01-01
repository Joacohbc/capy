//! The desktop transport for the shared commands of `capy-host` (D42): every entry of
//! `capy_host::host_commands!` becomes a `#[tauri::command]` here, so nothing is declared twice.

use std::sync::Arc;

use capy_host::re::Value;
use capy_host::HostState;
use tauri::ipc::{Channel, Response};
use tauri::{Manager, State};

/// A command's event stream over the Tauri channel the UI passed.
fn stream(channel: Channel<Value>) -> capy_host::Channel {
    capy_host::Channel::new(move |event| channel.send(event).is_ok())
}

/// The Tauri return type for each kind of command: `bytes` go out as a raw binary response.
macro_rules! tauri_ok {
    (bytes, $ok:ty) => { Response };
    ($kind:ident, $ok:ty) => { $ok };
}

macro_rules! tauri_value {
    (bytes, $value:expr) => { Response::new($value) };
    ($kind:ident, $value:expr) => { $value };
}

macro_rules! tauri_command {
    // Run in place, in the order the UI sent them (Tauri runs sync commands one at a time):
    // a thread pool would let keystrokes or watch updates overtake each other.
    (ordered, $name:ident, ($($arg:ident : $ty:ty),*), [$($ch:ident)?], $ok:ty, $err:ty) => {
        /// Shared command: see `capy_host::cmd`.
        #[tauri::command]
        #[allow(clippy::too_many_arguments)]
        pub fn $name($($arg: $ty,)* $($ch: Channel<Value>,)? host_state: State<'_, Arc<HostState>>) -> Result<$ok, $err> {
            capy_host::cmd::$name(host_state.inner(), $($arg,)* $(stream($ch))?)
        }
    };
    ($kind:ident, $name:ident, ($($arg:ident : $ty:ty),*), [$($ch:ident)?], $ok:ty, $err:ty) => {
        /// Shared command: see `capy_host::cmd`.
        #[tauri::command]
        #[allow(clippy::too_many_arguments)]
        pub async fn $name($($arg: $ty,)* $($ch: Channel<Value>,)? host_state: State<'_, Arc<HostState>>) -> Result<tauri_ok!($kind, $ok), $err> {
            let st = host_state.inner().clone();
            $( let $ch = stream($ch); )?
            let result: Result<$ok, $err> = tauri::async_runtime::spawn_blocking(move || capy_host::cmd::$name(&st, $($arg,)* $($ch)?))
                .await
                .map_err(|e| <$err>::from(e.to_string()))?;
            result.map(|value| tauri_value!($kind, value))
        }
    };
}

macro_rules! tauri_commands {
    ($( $kind:ident fn $name:ident ( $($arg:ident : $ty:ty),* $(,)? ) $(stream $ch:ident)? -> $ok:ty, $err:ty; )*) => {
        $( tauri_command!($kind, $name, ($($arg: $ty),*), [$($ch)?], $ok, $err); )*
    };
}

capy_host::host_commands!(tauri_commands);

/// `tauri::generate_handler!` over every shared command, for [`invoke_handler`].
macro_rules! shared_handler {
    ($( $kind:ident fn $name:ident ( $($arg:ident : $ty:ty),* $(,)? ) $(stream $ch:ident)? -> $ok:ty, $err:ty; )*) => {
        tauri::generate_handler![ $( $name ),* ]
    };
}

fn shared<R: tauri::Runtime>() -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    capy_host::host_commands!(shared_handler)
}

/// Routes shared commands to the wrappers above and everything else to `desktop`.
pub fn invoke_handler<R: tauri::Runtime>(
    desktop: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    let shared = shared::<R>();
    move |invoke| {
        if capy_host::is_shared(invoke.message.command()) {
            if let tauri::ipc::InvokeBody::Json(args) = invoke.message.payload() {
                if let Some(st) = invoke.message.webview_ref().try_state::<Arc<HostState>>() {
                    capy_host::cmd::browser_announce(&st, invoke.message.command(), args);
                }
            }
            shared(invoke)
        } else {
            desktop(invoke)
        }
    }
}
