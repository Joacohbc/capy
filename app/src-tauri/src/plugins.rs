//! Plugin host (.docs/plugins.md): trusted ES-module plugins with a manifest whose permissions are
//! enforced here. Built-in plugins ship inside the binary and are written to the state dir so
//! they can carry helper scripts; user plugins in ~/.config/capy/plugins override them by id.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use capy_rpc::{RpcRequest, RpcResponse};
use include_dir::{include_dir, Dir};
use serde::{Deserialize, Serialize};
use tauri::http::{Response, StatusCode};
use tauri::State;

use crate::remote::RemotePool;

static BUILTIN: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../plugins");

const EXEC_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_OUTPUT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SidebarSection {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Contributes {
    #[serde(default)]
    pub sidebar: Vec<SidebarSection>,
    /// Pet kinds (.docs/plugins.md §2). Passed through untouched: the UI validates them
    /// (`app/src/pets/spec.js`) and serves the sprite through `capy-plugin://`, which `inside()` guards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pets: Vec<serde_json::Value>,
    /// Tilesets pets walk on, passed through like `pets` (`parseTileset` validates them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<serde_json::Value>,
    /// Prebuilt tile structures, passed through like `tiles` (`parseStructure` validates them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub structures: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Manifest {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default = "default_main")]
    pub main: String,
    /// Position among sidebar sections; lower comes first.
    #[serde(default = "default_order")]
    pub order: i32,
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Where `exec` and `system` calls run in an SSH space: the space's host or always here.
    #[serde(default, rename = "runsOn", skip_serializing_if = "RunsOn::is_space")]
    pub runs_on: RunsOn,
    #[serde(default)]
    pub contributes: Contributes,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RunsOn {
    /// The active space's machine: local, or the SSH host of a remote space.
    #[default]
    Space,
    /// Always this machine (account-level data such as AI usage, or local helper scripts).
    Local,
}

impl RunsOn {
    fn is_space(&self) -> bool {
        *self == RunsOn::Space
    }
}

/// Host a plugin call runs on. Enforced here so a plugin pinned to this machine can never be
/// pointed at an SSH host by the WebView.
fn target_host(manifest: &Manifest, requested: Option<String>) -> Option<String> {
    match manifest.runs_on {
        RunsOn::Local => None,
        RunsOn::Space => requested.filter(|h| !h.is_empty()),
    }
}

fn default_order() -> i32 {
    100
}

fn default_main() -> String {
    "index.js".into()
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginInfo {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub dir: String,
    pub builtin: bool,
}

pub struct Plugins {
    builtin_dir: PathBuf,
    user_dir: PathBuf,
    sampler: Arc<Mutex<capy_core::sysinfo::Sampler>>,
    app_icons: Mutex<capy_core::appicons::AppIcons>,
}

impl Plugins {
    pub fn new(builtin_dir: PathBuf, user_dir: PathBuf) -> Self {
        if let Err(e) = install_builtins(&builtin_dir) {
            eprintln!("capy: cannot install built-in plugins: {e}");
        }
        Self { builtin_dir, user_dir, sampler: Arc::new(Mutex::new(Default::default())), app_icons: Default::default() }
    }

    fn all(&self) -> BTreeMap<String, PluginInfo> {
        let mut out = BTreeMap::new();
        for (dir, builtin) in [(&self.builtin_dir, true), (&self.user_dir, false)] {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(text) = std::fs::read_to_string(path.join("plugin.json")) else { continue };
                let manifest: Manifest = match serde_json::from_str(&text) {
                    Ok(m) => m,
                    Err(e) => {
                        eprintln!("capy: {}: invalid plugin.json: {e}", path.display());
                        continue;
                    }
                };
                if !valid_id(&manifest.id) || entry.file_name().to_str() != Some(manifest.id.as_str()) {
                    eprintln!("capy: {}: plugin id must match its folder", path.display());
                    continue;
                }
                out.insert(manifest.id.clone(), PluginInfo { manifest, dir: path.to_string_lossy().into_owned(), builtin });
            }
        }
        out
    }

    fn get(&self, id: &str) -> Result<PluginInfo, String> {
        self.all().remove(id).ok_or_else(|| format!("plugin desconocido: {id}"))
    }

    fn require(&self, id: &str, permission: &str) -> Result<PluginInfo, String> {
        let info = self.get(id)?;
        if info.manifest.permissions.iter().any(|p| p == permission) {
            Ok(info)
        } else {
            Err(format!("el plugin {id} no declaró el permiso «{permission}»"))
        }
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Writes the embedded plugins to disk, touching only files whose content changed.
fn install_builtins(dest: &Path) -> std::io::Result<()> {
    fn walk(dir: &Dir<'_>, dest: &Path) -> std::io::Result<()> {
        for file in dir.files() {
            let path = dest.join(file.path());
            if std::fs::read(&path).ok().as_deref() != Some(file.contents()) {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                capy_core::state::write_atomic(&path, file.contents())?;
            }
        }
        for sub in dir.dirs() {
            walk(sub, dest)?;
        }
        Ok(())
    }
    walk(&BUILTIN, dest)
}

/// A path inside the plugin folder; `..`, absolute paths and other escapes are refused.
fn inside(root: &Path, relative: &str) -> Option<PathBuf> {
    let rel = Path::new(relative.trim_start_matches('/'));
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    Some(root.join(rel))
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("js" | "mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}

/// `capy-plugin://<id>/<path>` → the file from that plugin's folder.
const APP_ICON_HOST: &str = "_appicon";

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn serve(plugins: &Plugins, request: &tauri::http::Request<Vec<u8>>) -> Response<Vec<u8>> {
    let uri = request.uri();
    let id = uri.host().unwrap_or_default();
    let reply = |status: StatusCode, mime: &str, body: Vec<u8>| {
        Response::builder()
            .status(status)
            .header("Content-Type", mime)
            .header("Access-Control-Allow-Origin", "*")
            .header("Cache-Control", "no-store")
            .body(body)
            .unwrap_or_default()
    };
    // capy-plugin://_appicon/<program>: the desktop icon of a running program (system permission
    // is not needed: it only reveals which icons are installed).
    if id == APP_ICON_HOST {
        let program = percent_decode(uri.path().trim_start_matches('/'));
        let label = uri.query().and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("name="))).map(percent_decode).unwrap_or_default();
        let found = plugins.app_icons.lock().ok().and_then(|mut icons| icons.lookup(&program, &label));
        return match found.and_then(|p| std::fs::read(&p).ok().map(|b| (p, b))) {
            Some((path, bytes)) => Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", mime(&path))
                .header("Access-Control-Allow-Origin", "*")
                .header("Cache-Control", "max-age=3600")
                .body(bytes)
                .unwrap_or_default(),
            None => reply(StatusCode::NOT_FOUND, "text/plain", Vec::new()),
        };
    }
    let Ok(info) = plugins.get(id) else { return reply(StatusCode::NOT_FOUND, "text/plain", b"unknown plugin".to_vec()) };
    let Some(path) = inside(Path::new(&info.dir), uri.path()) else { return reply(StatusCode::FORBIDDEN, "text/plain", Vec::new()) };
    match std::fs::read(&path) {
        Ok(bytes) => reply(StatusCode::OK, mime(&path), bytes),
        Err(_) => reply(StatusCode::NOT_FOUND, "text/plain", Vec::new()),
    }
}

/// Finds a program on PATH plus the places user-level installers put binaries, since a desktop
/// launch often has a shorter PATH than the login shell.
fn resolve_program(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(PathBuf::from(name));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    dirs.extend([home.join(".local/bin"), home.join(".cargo/bin"), home.join(".bun/bin"), home.join(".volta/bin"), PathBuf::from("/usr/local/bin")]);
    for managed in [home.join(".nvm/versions/node"), home.join(".local/share/fnm/node-versions")] {
        if let Ok(entries) = std::fs::read_dir(&managed) {
            let mut versions: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            versions.sort();
            for v in versions.into_iter().rev() {
                dirs.push(v.join("bin"));
                dirs.push(v.join("installation/bin"));
            }
        }
    }
    dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file())
}

#[derive(Serialize)]
pub struct ExecResult {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

fn run(argv: &[String], cwd: Option<&str>) -> Result<ExecResult, String> {
    let program = resolve_program(&argv[0]).ok_or_else(|| format!("no se encontró «{}»", argv[0]))?;
    let mut cmd = Command::new(&program);
    cmd.args(&argv[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    if let Some(dir) = program.parent() {
        // Scripts like `node` shebangs resolve their interpreter from PATH.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let joined = std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&path))).unwrap_or(path);
        cmd.env("PATH", joined);
    }
    capy_core::env::scrub_agent_markers(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", argv[0]))?;
    let mut out = child.stdout.take().ok_or("sin stdout")?;
    let mut err = child.stderr.take().ok_or("sin stderr")?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut out).take(MAX_OUTPUT as u64).read_to_end(&mut buf);
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut err).take(64 * 1024).read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        if start.elapsed() > EXEC_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let stdout = String::from_utf8_lossy(&reader.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).into_owned();
    match status {
        Some(s) => Ok(ExecResult { code: s.code(), stdout, stderr }),
        None => Err(format!("{} tardó más de {} s", argv[0], EXEC_TIMEOUT.as_secs())),
    }
}

#[tauri::command]
pub fn plugins_list(plugins: State<Plugins>) -> Vec<PluginInfo> {
    plugins.all().into_values().collect()
}

/// Runs `argv` (never through a shell) if the plugin declared `exec:<program>`, locally or on
/// `host` (see [`target_host`]).
#[tauri::command]
pub async fn plugin_exec(
    id: String,
    argv: Vec<String>,
    cwd: Option<String>,
    host: Option<String>,
    plugins: State<'_, Plugins>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<serde_json::Value, String> {
    let program = argv.first().ok_or("argv vacío")?;
    let base = program.rsplit('/').next().unwrap_or(program);
    let info = plugins.require(&id, &format!("exec:{base}"))?;
    let host = target_host(&info.manifest, host);
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref() {
        None => serde_json::to_value(run(&argv, cwd.as_deref())?).map_err(|e| e.to_string()),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::Exec { req, argv, cwd })? {
            RpcResponse::Json { json, .. } => serde_json::from_str(&json).map_err(|e| e.to_string()),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
}

// Both walk /proc (and ports probe localhost), so they run off the async runtime threads.
#[tauri::command]
pub async fn sys_snapshot(
    id: String,
    host: Option<String>,
    plugins: State<'_, Plugins>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<serde_json::Value, String> {
    let info = plugins.require(&id, "system")?;
    let host = target_host(&info.manifest, host);
    let sampler = plugins.sampler.clone();
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref() {
        None => serde_json::to_value(sampler.lock().unwrap_or_else(|e| e.into_inner()).sample()).map_err(|e| e.to_string()),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::SysSnapshot { req })? {
            RpcResponse::Json { json, .. } => serde_json::from_str(&json).map_err(|e| e.to_string()),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sys_ports(
    id: String,
    host: Option<String>,
    plugins: State<'_, Plugins>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<serde_json::Value, String> {
    let info = plugins.require(&id, "system")?;
    let host = target_host(&info.manifest, host);
    let sampler = plugins.sampler.clone();
    let remotes = remotes.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match host.as_deref() {
        None => serde_json::to_value(sampler.lock().unwrap_or_else(|e| e.into_inner()).ports()).map_err(|e| e.to_string()),
        Some(h) => match remotes.worker(h)?.request(|req| RpcRequest::SysPorts { req })? {
            RpcResponse::Json { json, .. } => serde_json::from_str(&json).map_err(|e| e.to_string()),
            other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
        },
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_paths_cannot_escape_their_folder() {
        let root = Path::new("/p/x");
        assert_eq!(inside(root, "/index.js"), Some(PathBuf::from("/p/x/index.js")));
        assert_eq!(inside(root, "lib/a.js"), Some(PathBuf::from("/p/x/lib/a.js")));
        assert_eq!(inside(root, "/../y/index.js"), None);
        assert_eq!(inside(root, "a/../../b"), None);
        assert!(valid_id("system-monitor") && !valid_id("../x") && !valid_id("A"));
    }

    #[test]
    fn builtin_manifests_parse_and_match_their_folders() {
        for dir in BUILTIN.dirs() {
            let id = dir.path().to_string_lossy();
            let file = dir.get_file(dir.path().join("plugin.json")).unwrap_or_else(|| panic!("{id}: missing plugin.json"));
            let manifest: Manifest = serde_json::from_slice(file.contents()).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert_eq!(manifest.id, id);
            if !manifest.contributes.sidebar.is_empty() {
                assert!(dir.get_file(dir.path().join(&manifest.main)).is_some(), "{id}: main missing");
            }
            for entry in manifest.contributes.pets.iter().chain(&manifest.contributes.tiles) {
                let sprite = entry["sprite"].as_str().unwrap_or_else(|| panic!("{id}: pet or tileset without sprite"));
                assert!(dir.get_file(dir.path().join(sprite)).is_some(), "{id}: sprite {sprite} missing");
            }
        }
    }

    #[test]
    fn local_plugins_never_reach_an_ssh_host() {
        let space: Manifest = serde_json::from_str(r#"{"id":"docker-monitor"}"#).unwrap();
        let local: Manifest = serde_json::from_str(r#"{"id":"ai-usage","runsOn":"local"}"#).unwrap();
        assert_eq!(target_host(&space, Some("rbpi".into())), Some("rbpi".into()));
        assert_eq!(target_host(&space, Some(String::new())), None);
        assert_eq!(target_host(&local, Some("rbpi".into())), None);
        assert!(serde_json::from_str::<Manifest>(r#"{"id":"x","runsOn":"mars"}"#).is_err());
        assert!(serde_json::to_string(&local).unwrap().contains(r#""runsOn":"local""#));
        assert!(!serde_json::to_string(&space).unwrap().contains("runsOn"));
    }

    #[test]
    fn manifests_without_pets_still_parse_and_pets_keep_their_fields() {
        let plain: Manifest = serde_json::from_str(r#"{"id":"x","contributes":{"sidebar":[{"id":"a","title":"A"}]}}"#).unwrap();
        assert!(plain.contributes.pets.is_empty() && plain.contributes.tiles.is_empty() && plain.contributes.structures.is_empty());
        assert!(!serde_json::to_string(&plain).unwrap().contains("pets"));
        let pets: Manifest = serde_json::from_str(r#"{"id":"x","contributes":{"pets":[{"id":"cat","sprite":"cat.png","frame":[32,32],"extra":1}]}}"#).unwrap();
        assert_eq!(pets.contributes.pets[0]["extra"], 1);
        assert!(serde_json::to_string(&pets).unwrap().contains("\"extra\":1"));
    }
}
