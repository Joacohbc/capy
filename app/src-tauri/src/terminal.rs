//! Desktop-only terminal helpers: notifications and pasting a clipboard image. The terminal
//! commands themselves are shared (`capy_host::cmd`).

use tauri::State;

/// Desktop notification through the session bus; failures are ignored (no notification daemon).
#[tauri::command]
pub async fn notify_desktop(title: String, body: String) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _ = notify_rust::Notification::new().appname("capy").summary(&title).body(&body).icon("utilities-terminal").show();
    })
    .await;
}

/// When the local clipboard holds an image, writes it as PNG under `/tmp/capy-prompts/` on the
/// space's machine and returns that path, so an agent in an SSH space can attach it (it cannot
/// read the user's clipboard). `None` when the clipboard holds no image. The image never crosses
/// the IPC: Rust reads, encodes and uploads it.
#[tauri::command]
pub async fn term_paste_image(
    app: tauri::AppHandle,
    host: Option<String>,
    ws: State<'_, crate::workspace::Workspaces>,
) -> Result<Option<String>, String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let Ok(image) = app.clipboard().read_image() else { return Ok(None) };
    let png = capy_core::paste::encode_png(image.rgba(), image.width(), image.height())?;
    let workspace = ws.get(host.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || {
        let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let name = capy_core::paste::paste_file_name(millis);
        let exported = workspace.export_prompt("paste".into(), String::new(), vec![(name.clone(), png)])?;
        Ok(Some(format!("{}/assets/{name}", exported.dir)))
    })
    .await
    .map_err(|e| e.to_string())?
}
