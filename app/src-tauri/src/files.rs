//! Desktop-only file commands. The explorer, editor, theme and backup commands are shared with
//! `capy-web` and live in `capy_host::cmd` (D42).

use std::path::Path;

/// Opens a local file with the desktop's default application.
#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    if !path.starts_with('/') || !Path::new(&path).exists() {
        return Err("ruta inválida".into());
    }
    let mut child = std::process::Command::new("xdg-open")
        .arg(&path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo abrir: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
