//! Installed Chromium browsers: their catalog and profiles (to open pages in the one of the user), and the headless one
//! that browser panels drive over the DevTools protocol (D61).

mod agent;
mod cdp;
mod pool;
mod tab;

use std::path::{Path, PathBuf};

use serde::Serialize;

pub use agent::{Action, Outcome};
pub use pool::{Pool, HIDDEN_LIMIT};
pub use tab::{Input, MouseAction, Sink, Size, Tab, Viewer};

/// The profile that leaves nothing behind.
pub const CLEAN: &str = "clean";
/// Session of the agent in a terminal: temporary like a clean one, and shared with nobody. A dot is
/// not valid in the name of a profile of the user, so they never meet.
const AGENT: &str = "agent.";

pub fn agent_profile(terminal: u64) -> String {
    format!("{AGENT}{terminal}")
}

fn is_agent(profile: &str) -> bool {
    profile.strip_prefix(AGENT).is_some_and(|terminal| terminal.parse::<u64>().is_ok())
}

/// Whether nothing of the profile is kept once its panels are closed.
fn is_temporary(profile: &str) -> bool {
    profile == CLEAN || is_agent(profile)
}

/// Panels keep their address in the saved layout, which is at most 1 MiB per Space.
const MAX_URL_BYTES: usize = 16 * 1024;

pub struct Catalog {
    pub id: &'static str,
    pub name: &'static str,
    pub bins: &'static [&'static str],
    pub config_dirs: &'static [&'static str],
}

pub const CATALOG: &[Catalog] = &[
    Catalog { id: "chrome", name: "Google Chrome", bins: &["google-chrome", "google-chrome-stable"], config_dirs: &[".config/google-chrome"] },
    Catalog { id: "chromium", name: "Chromium", bins: &["chromium", "chromium-browser"], config_dirs: &[".config/chromium", "snap/chromium/common/chromium"] },
    Catalog { id: "brave", name: "Brave", bins: &["brave-browser", "brave"], config_dirs: &[".config/BraveSoftware/Brave-Browser"] },
    Catalog { id: "vivaldi", name: "Vivaldi", bins: &["vivaldi", "vivaldi-stable"], config_dirs: &[".config/vivaldi"] },
    Catalog { id: "edge", name: "Microsoft Edge", bins: &["microsoft-edge", "microsoft-edge-stable"], config_dirs: &[".config/microsoft-edge"] },
    Catalog { id: "opera", name: "Opera", bins: &["opera"], config_dirs: &[".config/opera"] },
];

/// The first installed browser of the catalogue.
pub fn first_installed() -> Option<&'static str> {
    CATALOG.iter().find(|c| find_bin(c.bins).is_some()).map(|c| c.id)
}

pub fn find_bin(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    names.iter().find_map(|name| std::env::split_paths(&path).map(|dir| dir.join(name)).find(|p| p.is_file()))
}

/// The catalog entry and executable of a browser id coming from the UI.
pub fn installed(id: &str) -> Result<(&'static Catalog, PathBuf), String> {
    let entry = CATALOG.iter().find(|c| c.id == id).ok_or("navegador desconocido")?;
    let bin = find_bin(entry.bins).ok_or_else(|| format!("{} no está instalado", entry.name))?;
    Ok((entry, bin))
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub email: String,
}

/// Profiles listed in a browser's `Local State`, "Default" first, with the clean session on top.
pub fn parse_profiles(local_state: &str) -> Vec<Profile> {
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

pub fn profiles_in(home: &Path, config_dirs: &[&str]) -> Vec<Profile> {
    let text = config_dirs.iter().find_map(|rel| std::fs::read_to_string(home.join(rel).join("Local State")).ok());
    parse_profiles(&text.unwrap_or_default())
}

/// What a panel may open, the rule of `open_url`: `https`, or `http` on this machine.
pub fn is_panel_url(url: &str) -> bool {
    if url.len() > MAX_URL_BYTES || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // `http://localhost@evil.com` goes to evil.com.
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    match scheme {
        "https" => true,
        "http" => {
            let host = match authority.rsplit_once(':') {
                Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
                _ => authority,
            };
            host.eq_ignore_ascii_case("localhost") || host == "[::1]" || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
        }
        _ => false,
    }
}

/// Names of capy's own browser profiles; they become a folder name.
pub fn is_profile_name(name: &str) -> bool {
    (1..=40).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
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
    fn panels_open_https_and_local_http_only() {
        for ok in ["https://translate.google.com/", "http://localhost:3000/x", "http://localhost", "http://127.0.0.1:80", "http://127.1.2.3/", "http://[::1]:8080/"] {
            assert!(is_panel_url(ok), "{ok}");
        }
        for bad in ["http://example.com/", "http://localhost.evil.com/", "http://localhost@evil.com/", "http://localhost:80@evil.com/", "http://localhost\\@evil.com", "file:///etc/passwd", "chrome://settings", "javascript:alert(1)", "data:text/html,x", "about:blank", "https://", "https://a b", ""] {
            assert!(!is_panel_url(bad), "{bad}");
        }
        assert!(!is_panel_url(&format!("https://a.b/{}", "x".repeat(MAX_URL_BYTES))));
    }

    #[test]
    fn profile_names_stay_inside_their_folder() {
        assert!(is_profile_name("trabajo_2") && is_profile_name("default"));
        for bad in ["", "..", "a/b", ".clean-1", "a b", "ñ"] {
            assert!(!is_profile_name(bad), "{bad}");
        }
        assert!(!is_profile_name(&"a".repeat(41)));
    }
}
