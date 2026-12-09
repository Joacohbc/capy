//! Desktop-only helpers of the Git panel: opening links and VS Code. Git itself is shared
//! (`capy_host::cmd`).

use std::process::{Command, Stdio};

fn launch(program: &str, arg: &str) -> Result<(), String> {
    let mut child = Command::new(program)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo abrir {program}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}


#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    let local = ["http://localhost:", "http://127.0.0.1:", "http://[::1]:"].iter().any(|p| url.starts_with(p));
    if !url.starts_with("https://") && !local {
        return Err("solo se abren enlaces https o http locales".into());
    }
    launch("xdg-open", &url)
}

#[tauri::command]
pub fn open_in_vscode(path: String) -> Result<(), String> {
    if !path.starts_with('/') {
        return Err("ruta inválida".into());
    }
    launch("code", &path)
}
