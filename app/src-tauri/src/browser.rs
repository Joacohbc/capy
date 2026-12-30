//! Browser panels (D61): thin commands over [`capy_core::browser::Pool`]. Pages come out as raw
//! JPEG bytes when the panel asks for them, like terminal frames.

use std::sync::Arc;

use capy_core::browser::{self, Input, Pool, Size, Viewer};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::ipc::{Channel, Response};
use tauri::{Emitter, State};

type Browsers<'a> = State<'a, Arc<Pool>>;

/// Runs work that waits for the browser off the main thread.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[derive(Serialize)]
pub struct PanelBrowser {
    id: &'static str,
    name: &'static str,
    /// capy's own profiles, not the user's: browsers refuse to be driven on their default folder.
    profiles: Vec<String>,
}

#[tauri::command]
pub async fn browser_list(pool: Browsers<'_>) -> Result<Vec<PanelBrowser>, String> {
    let pool = pool.inner().clone();
    blocking(move || {
        let installed = browser::CATALOG.iter().filter(|c| browser::find_bin(c.bins).is_some());
        Ok(installed.map(|c| PanelBrowser { id: c.id, name: c.name, profiles: pool.profiles(c.id) }).collect())
    })
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn browser_open(pool: Browsers<'_>, panel: String, browser: String, profile: String, url: String, viewer: String, size: Size, events: Channel<Value>) -> Result<(), String> {
    let pool = pool.inner().clone();
    pool.expect(&panel, &viewer);
    let viewer = Viewer { id: viewer, size, sink: Arc::new(move |event| drop(events.send(event))) };
    blocking(move || pool.open(&panel, &browser, &profile, &url, viewer)).await
}

#[tauri::command]
pub fn browser_hide(pool: Browsers<'_>, panel: String, viewer: String) {
    pool.hide(&panel, Some(&viewer));
}

/// The window (re)loaded: panels it no longer shows must not stay loaded forever.
#[tauri::command]
pub fn browser_hide_all(pool: Browsers<'_>) {
    pool.hide_all();
}

#[tauri::command]
pub async fn browser_close(pool: Browsers<'_>, panel: String) -> Result<(), String> {
    let pool = pool.inner().clone();
    pool.forget(&panel);
    blocking(move || {
        pool.close(&panel);
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn browser_resize(pool: Browsers<'_>, panel: String, size: Size) -> Result<(), String> {
    pool.tab(&panel)?.resize(size)
}

/// In place, so keys and clicks keep their order; it only queues them.
#[tauri::command]
pub fn browser_input(pool: Browsers<'_>, panel: String, input: Input) -> Result<(), String> {
    pool.tab(&panel)?.input(input)
}

#[tauri::command]
pub fn browser_frame(pool: Browsers<'_>, panel: String) -> Result<Response, String> {
    Ok(Response::new(pool.tab(&panel)?.take_frame()))
}

#[tauri::command]
pub fn browser_navigate(pool: Browsers<'_>, panel: String, url: String) -> Result<(), String> {
    if !browser::is_panel_url(&url) {
        return Err("solo se abren direcciones https o http locales".into());
    }
    pool.tab(&panel)?.navigate(&url)
}

#[tauri::command]
pub fn browser_reload(pool: Browsers<'_>, panel: String) -> Result<(), String> {
    pool.tab(&panel)?.reload()
}

#[tauri::command]
pub async fn browser_go(pool: Browsers<'_>, panel: String, step: i64) -> Result<(), String> {
    let tab = pool.tab(&panel)?;
    blocking(move || tab.go(step.signum())).await
}

#[tauri::command]
pub async fn browser_copy(pool: Browsers<'_>, panel: String) -> Result<String, String> {
    let tab = pool.tab(&panel)?;
    blocking(move || tab.copy()).await
}

#[tauri::command]
pub async fn browser_files(pool: Browsers<'_>, panel: String, request: u64, paths: Vec<String>) -> Result<(), String> {
    let tab = pool.tab(&panel)?;
    blocking(move || tab.choose_files(request, &paths)).await
}

#[tauri::command]
pub fn browser_dialog(pool: Browsers<'_>, panel: String, accept: bool) -> Result<(), String> {
    pool.tab(&panel)?.answer_dialog(accept)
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
