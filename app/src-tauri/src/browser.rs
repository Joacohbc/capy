//! Browser panels (D61): the desktop-only commands over [`capy_core::browser::Pool`]. The panel
//! commands themselves are shared with `capy-web` (`capy-host`).

use std::sync::Arc;

use capy_core::browser::Pool;
use serde_json::json;
use tauri::{Emitter, State};

type Browsers<'a> = State<'a, Arc<Pool>>;

/// Runs work that waits for the browser off the main thread.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// The user lets an agent use the web in its own session, or stops it.
#[tauri::command]
pub fn browser_agent_allow(pool: Browsers<'_>, profile: String, allowed: bool) {
    pool.allow(&profile, allowed);
}

/// Returns when the user closes the sign-in window; `browser-signed-in` tells every panel of
/// that profile to load again.
#[tauri::command]
pub async fn browser_sign_in(app: tauri::AppHandle, pool: Browsers<'_>, browser: String, profile: String, url: String) -> Result<(), String> {
    let pool = pool.inner().clone();
    let of = json!({ "browser": browser, "profile": profile });
    let result = blocking(move || pool.sign_in(&browser, &profile, &url)).await;
    let _ = app.emit("browser-signed-in", of);
    result
}
