//! Plugin host (.docs/plugins.md): trusted ES-module plugins with a manifest whose permissions are
//! enforced here. Built-in plugins ship inside the binary and are written to the state dir so
//! they can carry helper scripts; user plugins in ~/.config/capy/plugins override them by id.

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use capy_core::exec::ExecResult;
use capy_core::sysinfo::{Port, Snapshot};
use capy_rpc::poll::{Emit, PollResult, PollSpec, Poller};
use capy_rpc::{Call, RpcRequest};
use include_dir::{include_dir, Dir};
use serde::{Deserialize, Serialize};
use tauri::http::{Response, StatusCode};
use tauri::{AppHandle, Emitter, State};

use crate::remote::RemotePool;
use crate::workspace::{on, Workspaces};

static BUILTIN: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../plugins");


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
    /// (`app/src/pets/spec.js`) and serves the sprite sheet or live SVGs through `capy-plugin://`, which `inside()` guards.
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
    app_icons: Mutex<capy_core::appicons::AppIcons>,
}

impl Plugins {
    pub fn new(builtin_dir: PathBuf, user_dir: PathBuf) -> Self {
        if let Err(e) = install_builtins(&builtin_dir) {
            eprintln!("capy: cannot install built-in plugins: {e}");
        }
        Self { builtin_dir, user_dir, app_icons: Default::default() }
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

#[tauri::command]
pub fn plugins_list(plugins: State<Plugins>) -> Vec<PluginInfo> {
    plugins.all().into_values().collect()
}

/// Runs `argv` (never through a shell) if the plugin declared `exec:<program>`, locally or on
/// the space's host (see [`target_host`]).
#[tauri::command]
pub async fn plugin_exec(
    id: String,
    argv: Vec<String>,
    cwd: Option<String>,
    host: Option<String>,
    plugins: State<'_, Plugins>,
    ws: State<'_, Workspaces>,
) -> Result<ExecResult, String> {
    let program = argv.first().ok_or("argv vacío")?;
    let base = program.rsplit('/').next().unwrap_or(program);
    let info = plugins.require(&id, &format!("exec:{base}"))?;
    on(&ws, target_host(&info.manifest, host), move |w| w.exec(argv, cwd)).await
}

// Both walk /proc (and ports probe localhost), so they run off the async runtime threads.
#[tauri::command]
pub async fn sys_snapshot(id: String, host: Option<String>, plugins: State<'_, Plugins>, ws: State<'_, Workspaces>) -> Result<Snapshot, String> {
    let info = plugins.require(&id, "system")?;
    on(&ws, target_host(&info.manifest, host), |w| w.sys_snapshot()).await
}

#[tauri::command]
pub async fn sys_ports(id: String, host: Option<String>, plugins: State<'_, Plugins>, ws: State<'_, Workspaces>) -> Result<Vec<Port>, String> {
    let info = plugins.require(&id, "system")?;
    on(&ws, target_host(&info.manifest, host), |w| w.sys_ports()).await
}

/// What a section wants sampled, as `capy.watch` sends it.
#[derive(Debug, Clone, Deserialize)]
pub struct WatchSpec {
    #[serde(default)]
    pub exec: Option<Vec<String>>,
    /// `"snapshot"` or `"ports"`.
    #[serde(default)]
    pub system: Option<String>,
    pub every: u32,
    #[serde(default)]
    pub wake: Option<Vec<String>>,
}

fn program_permission(argv: &[String]) -> Result<String, String> {
    let program = argv.first().ok_or("argv vacío")?;
    Ok(format!("exec:{}", program.rsplit('/').next().unwrap_or(program)))
}

/// Turns a section's request into a subscription, checking every program it would run (the
/// sampled one and the wake command) against the plugin's declared permissions.
fn poll_spec(key: String, spec: WatchSpec, has: impl Fn(&str) -> bool) -> Result<PollSpec, String> {
    let need = |perm: String| if has(&perm) { Ok(()) } else { Err(format!("el plugin no declaró el permiso «{perm}»")) };
    let call = match (spec.exec, spec.system.as_deref()) {
        (Some(argv), None) => {
            need(program_permission(&argv)?)?;
            Call::Exec { argv, cwd: None }
        }
        (None, Some("snapshot")) => {
            need("system".into())?;
            Call::SysSnapshot {}
        }
        (None, Some("ports")) => {
            need("system".into())?;
            Call::SysPorts {}
        }
        _ => return Err("watch: indica `exec` o `system` («snapshot» o «ports»)".into()),
    };
    if let Some(wake) = &spec.wake {
        need(program_permission(wake)?)?;
    }
    Ok(PollSpec { key, call, every_ms: spec.every, wake: spec.wake })
}

/// Subscriptions of every section, per machine. Local ones run in `local`; remote ones are sent
/// whole to the host's worker, which samples next to the data and pushes changes.
pub struct Polls {
    local: Poller,
    specs: Mutex<HashMap<Option<String>, BTreeMap<String, PollSpec>>>,
    remotes: Arc<RemotePool>,
}

impl Polls {
    pub fn new(workspaces: &Workspaces, remotes: Arc<RemotePool>, app: AppHandle) -> Self {
        let emit: Emit = Arc::new(move |key, result| emit_poll(&app, None, key, result));
        Self { local: Poller::new(workspaces.local.clone(), emit), specs: Mutex::default(), remotes }
    }

    fn update(&self, host: Option<String>, change: impl FnOnce(&mut BTreeMap<String, PollSpec>)) -> Result<(), String> {
        let specs: Vec<PollSpec> = {
            let mut all = self.specs.lock().unwrap_or_else(|e| e.into_inner());
            let set = all.entry(host.clone()).or_default();
            change(set);
            set.values().cloned().collect()
        };
        match host {
            None => {
                self.local.set(specs);
                Ok(())
            }
            Some(h) => self.remotes.worker(&h)?.send(RpcRequest::Poll { specs }),
        }
    }
}

/// Subscriptions are per window (`<window>|<plugin>/<key>`): each window gets its own first
/// sample, and closing a section in one never stops it in another.
fn poll_key(window: &str, id: &str, key: &str) -> String {
    format!("{window}|{id}/{key}")
}

/// `plugin-poll` event to the window that subscribed: `{ host, key, value }` or `{ host, key, error }`.
pub fn emit_poll(app: &AppHandle, host: Option<&str>, key: &str, result: PollResult) {
    let Some((window, key)) = key.split_once('|') else { return };
    let payload = match result {
        Ok(reply) => serde_json::json!({ "host": host, "key": key, "value": reply.to_json() }),
        Err(error) => serde_json::json!({ "host": host, "key": key, "error": error }),
    };
    let _ = app.emit_to(window, "plugin-poll", payload);
}

#[tauri::command]
pub fn plugin_watch(
    id: String,
    key: String,
    spec: WatchSpec,
    host: Option<String>,
    window: tauri::Window,
    plugins: State<Plugins>,
    polls: State<Polls>,
) -> Result<(), String> {
    let info = plugins.get(&id)?;
    let spec = poll_spec(poll_key(window.label(), &id, &key), spec, |perm| info.manifest.permissions.iter().any(|p| p == perm))?;
    polls.update(target_host(&info.manifest, host), |set| {
        set.insert(spec.key.clone(), spec);
    })
}

#[tauri::command]
pub fn plugin_unwatch(
    id: String,
    key: String,
    host: Option<String>,
    window: tauri::Window,
    plugins: State<Plugins>,
    polls: State<Polls>,
) -> Result<(), String> {
    let info = plugins.get(&id)?;
    polls.update(target_host(&info.manifest, host), |set| {
        set.remove(&poll_key(window.label(), &id, &key));
    })
}

/// A closed window cannot unsubscribe: drop its samplers here and on every host.
pub fn forget_window(polls: &Polls, window: &str) {
    let prefix = format!("{window}|");
    let hosts: Vec<Option<String>> = polls.specs.lock().unwrap_or_else(|e| e.into_inner()).keys().cloned().collect();
    for host in hosts {
        let _ = polls.update(host, |set| set.retain(|k, _| !k.starts_with(&prefix)));
    }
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
            // Every image a pet or tileset names ships with it: a sheet (`sprite`) or a live SVG per variant.
            for entry in manifest.contributes.pets.iter().chain(&manifest.contributes.tiles) {
                let variants = entry["animations"].as_object().into_iter().flat_map(|a| a.values()).flat_map(|v| v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]));
                let mut images: Vec<String> = variants.filter_map(|v| v["svg"].as_str().map(str::to_owned)).collect();
                images.extend(entry["sprite"].as_str().map(str::to_owned));
                assert!(!images.is_empty(), "{id}: pet or tileset without images");
                for image in images {
                    assert!(dir.get_file(dir.path().join(&image)).is_some(), "{id}: {image} missing");
                }
            }
        }
    }

    fn watch(exec: Option<&[&str]>, system: Option<&str>, wake: Option<&[&str]>) -> WatchSpec {
        let owned = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        WatchSpec { exec: exec.map(owned), system: system.map(str::to_owned), every: 10_000, wake: wake.map(owned) }
    }

    #[test]
    fn poll_keys_are_scoped_to_their_window() {
        assert_eq!(poll_key("main", "docker-monitor", "ps"), "main|docker-monitor/ps");
        assert_ne!(poll_key("main", "d", "ps"), poll_key("w2", "d", "ps"));
    }

    #[test]
    fn watches_need_the_permission_of_every_program_they_run() {
        let docker = |p: &str| p == "exec:docker";
        let spec = poll_spec("d/ps".into(), watch(Some(&["docker", "ps"]), None, Some(&["docker", "events"])), docker).unwrap();
        assert!(matches!(spec.call, Call::Exec { .. }) && spec.wake.is_some());
        assert!(poll_spec("d/x".into(), watch(Some(&["/usr/bin/curl"]), None, None), docker).is_err());
        assert!(poll_spec("d/x".into(), watch(Some(&["docker"]), None, Some(&["sh", "-c", "x"])), docker).is_err(), "wake programs are checked too");
        assert!(poll_spec("s/x".into(), watch(None, Some("snapshot"), None), docker).is_err());
        assert!(matches!(poll_spec("s/x".into(), watch(None, Some("ports"), None), |p| p == "system").unwrap().call, Call::SysPorts {}));
        assert!(poll_spec("s/x".into(), watch(None, None, None), |_| true).is_err());
        assert!(poll_spec("s/x".into(), watch(Some(&["docker"]), Some("ports"), None), |_| true).is_err());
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
