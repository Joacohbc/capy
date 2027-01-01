//! Pages in the browser of the user: finds the installed Chromium browsers with their profiles and opens a link in
//! one of them, as a normal window, an app window or a throwaway clean session.

use capy_core::browser::{find_bin, installed, profiles_in, Profile, CATALOG, CLEAN};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Serialize)]
pub struct Browser {
    id: &'static str,
    name: &'static str,
    profiles: Vec<Profile>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn is_web_url(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://")) && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn launch_args(profile: &str, clean_dir: &Path, url: Option<&str>, app: bool) -> Vec<String> {
    let mut args = if profile == CLEAN {
        vec![format!("--user-data-dir={}", clean_dir.display()), "--no-first-run".into(), "--no-default-browser-check".into()]
    } else {
        vec![format!("--profile-directory={profile}")]
    };
    match (url, app) {
        (Some(url), true) => args.push(format!("--app={url}")),
        (Some(url), false) => args.extend(["--".to_string(), url.to_string()]),
        (None, _) => {}
    }
    args
}

#[tauri::command]
pub async fn web_browsers() -> Result<Vec<Browser>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        CATALOG
            .iter()
            .filter(|c| find_bin(c.bins).is_some())
            .map(|c| Browser { id: c.id, name: c.name, profiles: profiles_in(&home(), c.config_dirs) })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn web_launch(browser: String, profile: String, url: Option<String>, app: bool) -> Result<(), String> {
    let (entry, bin) = installed(&browser)?;
    let url = url.filter(|u| !u.is_empty());
    if url.as_deref().is_some_and(|u| !is_web_url(u)) {
        return Err("solo se abren enlaces http o https".into());
    }
    if app && url.is_none() {
        return Err("falta el link para abrirlo como app".into());
    }
    if profile != CLEAN && !profiles_in(&home(), entry.config_dirs).iter().any(|p| p.id == profile) {
        return Err(format!("el perfil «{profile}» no existe en {}", entry.name));
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let clean_dir = std::env::temp_dir().join(format!("capy-web-clean-{stamp}"));
    if profile == CLEAN {
        std::fs::create_dir_all(&clean_dir).map_err(|e| e.to_string())?;
    }
    let mut cmd = Command::new(&bin);
    capy_core::env::scrub_agent_markers(&mut cmd);
    let mut child = cmd
        .args(launch_args(&profile, &clean_dir, url.as_deref(), app))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo abrir {}: {e}", entry.name))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_args_keep_the_url_out_of_flag_position() {
        let dir = Path::new("/tmp/x");
        assert_eq!(launch_args("Default", dir, Some("https://a.b"), false), ["--profile-directory=Default", "--", "https://a.b"]);
        assert_eq!(launch_args("Default", dir, Some("http://localhost:3000"), true), ["--profile-directory=Default", "--app=http://localhost:3000"]);
        assert_eq!(launch_args("clean", dir, None, false), ["--user-data-dir=/tmp/x", "--no-first-run", "--no-default-browser-check"]);
        assert!(is_web_url("http://localhost:3000/x") && !is_web_url("file:///etc/passwd") && !is_web_url("https://a b"));
    }
}
