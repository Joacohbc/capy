//! Web launcher: finds the installed Chromium browsers with their profiles and opens a link in
//! one of them, as a normal window, an app window or a throwaway clean session.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const CLEAN: &str = "clean";

struct Catalog {
    id: &'static str,
    name: &'static str,
    bins: &'static [&'static str],
    config_dirs: &'static [&'static str],
}

const CATALOG: &[Catalog] = &[
    Catalog { id: "chrome", name: "Google Chrome", bins: &["google-chrome", "google-chrome-stable"], config_dirs: &[".config/google-chrome"] },
    Catalog { id: "chromium", name: "Chromium", bins: &["chromium", "chromium-browser"], config_dirs: &[".config/chromium", "snap/chromium/common/chromium"] },
    Catalog { id: "brave", name: "Brave", bins: &["brave-browser", "brave"], config_dirs: &[".config/BraveSoftware/Brave-Browser"] },
    Catalog { id: "vivaldi", name: "Vivaldi", bins: &["vivaldi", "vivaldi-stable"], config_dirs: &[".config/vivaldi"] },
    Catalog { id: "edge", name: "Microsoft Edge", bins: &["microsoft-edge", "microsoft-edge-stable"], config_dirs: &[".config/microsoft-edge"] },
    Catalog { id: "opera", name: "Opera", bins: &["opera"], config_dirs: &[".config/opera"] },
];

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub email: String,
}

#[derive(Serialize)]
pub struct Browser {
    id: &'static str,
    name: &'static str,
    profiles: Vec<Profile>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn find_bin(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    names.iter().find_map(|name| std::env::split_paths(&path).map(|dir| dir.join(name)).find(|p| p.is_file()))
}

/// Profiles listed in a browser's `Local State`, "Default" first, with the clean session on top.
fn parse_profiles(local_state: &str) -> Vec<Profile> {
    let clean = Profile { id: CLEAN.into(), name: "Clean".into(), email: String::new() };
    let parsed: serde_json::Value = serde_json::from_str(local_state).unwrap_or_default();
    let Some(cache) = parsed.pointer("/profile/info_cache").and_then(|c| c.as_object()) else { return vec![clean] };
    let text = |meta: &serde_json::Value, key: &str| meta.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut profiles: Vec<Profile> = cache
        .iter()
        .map(|(id, meta)| {
            let name = text(meta, "name");
            let email = [text(meta, "user_name"), text(meta, "gaia_name")].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            Profile { id: id.clone(), name: if name.is_empty() { id.clone() } else { name }, email }
        })
        .collect();
    profiles.sort_by(|a, b| (a.id != "Default").cmp(&(b.id != "Default")).then_with(|| a.name.cmp(&b.name)));
    std::iter::once(clean).chain(profiles).collect()
}

fn profiles_in(config_dirs: &[&str]) -> Vec<Profile> {
    let home = home();
    let text = config_dirs.iter().find_map(|rel| std::fs::read_to_string(home.join(rel).join("Local State")).ok());
    parse_profiles(&text.unwrap_or_default())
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
            .map(|c| Browser { id: c.id, name: c.name, profiles: profiles_in(c.config_dirs) })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn web_launch(browser: String, profile: String, url: Option<String>, app: bool) -> Result<(), String> {
    let entry = CATALOG.iter().find(|c| c.id == browser).ok_or("navegador desconocido")?;
    let bin = find_bin(entry.bins).ok_or_else(|| format!("{} no está instalado", entry.name))?;
    let url = url.filter(|u| !u.is_empty());
    if url.as_deref().is_some_and(|u| !is_web_url(u)) {
        return Err("solo se abren enlaces http o https".into());
    }
    if app && url.is_none() {
        return Err("falta el link para abrirlo como app".into());
    }
    if profile != CLEAN && !profiles_in(entry.config_dirs).iter().any(|p| p.id == profile) {
        return Err(format!("el perfil «{profile}» no existe en {}", entry.name));
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let clean_dir = std::env::temp_dir().join(format!("capy-web-clean-{stamp}"));
    if profile == CLEAN {
        std::fs::create_dir_all(&clean_dir).map_err(|e| e.to_string())?;
    }
    let mut child = Command::new(&bin)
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
    fn profiles_put_clean_and_default_first() {
        let state = r#"{"profile":{"info_cache":{
            "Profile 2":{"name":"Trabajo","user_name":"a@b.c"},
            "Default":{"name":"Personal","gaia_name":"Ana"},
            "Profile 1":{"name":""}}}}"#;
        let ids: Vec<_> = parse_profiles(state).into_iter().map(|p| (p.id, p.name, p.email)).collect();
        assert_eq!(ids, vec![
            ("clean".into(), "Clean".into(), "".into()),
            ("Default".into(), "Personal".into(), "Ana".into()),
            ("Profile 1".into(), "Profile 1".into(), "".into()),
            ("Profile 2".into(), "Trabajo".into(), "a@b.c".into()),
        ]);
        assert_eq!(parse_profiles("not json").len(), 1);
    }

    #[test]
    fn launch_args_keep_the_url_out_of_flag_position() {
        let dir = Path::new("/tmp/x");
        assert_eq!(launch_args("Default", dir, Some("https://a.b"), false), ["--profile-directory=Default", "--", "https://a.b"]);
        assert_eq!(launch_args("Default", dir, Some("http://localhost:3000"), true), ["--profile-directory=Default", "--app=http://localhost:3000"]);
        assert_eq!(launch_args("clean", dir, None, false), ["--user-data-dir=/tmp/x", "--no-first-run", "--no-default-browser-check"]);
        assert!(is_web_url("http://localhost:3000/x") && !is_web_url("file:///etc/passwd") && !is_web_url("https://a b"));
    }
}
