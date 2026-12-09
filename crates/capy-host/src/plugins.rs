//! Plugin host (.docs/plugins.md): trusted ES-module plugins with a manifest whose permissions are
//! enforced here, for every transport. Built-in plugins ship inside the binary and are written to
//! the state dir so they can carry helper scripts; user plugins in ~/.config/capy/plugins override
//! them by id. Their files are served by each transport (`capy-plugin://` on the desktop,
//! `/capy-plugin/` in `capy-web`) through [`Plugins::asset`].

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use capy_rpc::poll::{Emit, PollResult, PollSpec, Poller};
use capy_rpc::{Call, RpcRequest, Workspace};
use include_dir::{include_dir, Dir};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::state::{lock, remote_host, HostWorkspaces};

pub static BUILTIN: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../plugins");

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
pub fn target_host(manifest: &Manifest, requested: Option<String>) -> Option<String> {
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

    pub fn all(&self) -> BTreeMap<String, PluginInfo> {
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

    pub fn get(&self, id: &str) -> Result<PluginInfo, String> {
        self.all().remove(id).ok_or_else(|| format!("plugin desconocido: {id}"))
    }

    pub fn require(&self, id: &str, permission: &str) -> Result<PluginInfo, String> {
        let info = self.get(id)?;
        if info.manifest.permissions.iter().any(|p| p == permission) {
            Ok(info)
        } else {
            Err(format!("el plugin {id} no declaró el permiso «{permission}»"))
        }
    }
}

pub fn valid_id(id: &str) -> bool {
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
pub fn inside(root: &Path, relative: &str) -> Option<PathBuf> {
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

/// Plugin id under which [`Plugins::asset`] serves app icons (`_appicon/<program>?name=<label>`).
const APP_ICON_HOST: &str = "_appicon";

/// A program or window name an icon is looked up by: no path separators, NUL or leading dot.
fn icon_key(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', '\0'])
}

/// `%xx` escapes of a URL path or query, decoded once (invalid UTF-8 is replaced).
pub fn percent_decode(text: &str) -> String {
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

/// A plugin file (or `_appicon/<program>` icon) as a transport sends it.
#[derive(Debug, PartialEq, Eq)]
pub struct Asset {
    pub status: u16,
    pub mime: &'static str,
    pub body: Vec<u8>,
    /// `Cache-Control` value.
    pub cache: &'static str,
}

impl Plugins {
    /// `<id>/<path>` of a plugin folder, or `_appicon/<program>?name=<label>`: the desktop icon of
    /// a running program (no permission needed: it only reveals which icons are installed).
    /// `path` and `query` come percent-encoded, as in the URL.
    pub fn asset(&self, id: &str, path: &str, query: Option<&str>) -> Asset {
        let plain = |status, body: &[u8]| Asset { status, mime: "text/plain", body: body.to_vec(), cache: "no-store" };
        if id == APP_ICON_HOST {
            let program = percent_decode(path.trim_start_matches('/'));
            let label = query.and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("name="))).map(percent_decode).unwrap_or_default();
            // Names to look up, never paths: the icon lookup takes absolute and `..` paths as-is.
            if !icon_key(&program) || !(label.is_empty() || icon_key(&label)) {
                return plain(404, b"");
            }
            let found = self.app_icons.lock().ok().and_then(|mut icons| icons.lookup(&program, &label));
            return match found.and_then(|p| std::fs::read(&p).ok().map(|b| (p, b))) {
                Some((path, body)) => Asset { status: 200, mime: mime(&path), body, cache: "max-age=3600" },
                None => plain(404, b""),
            };
        }
        let Ok(info) = self.get(id) else { return plain(404, b"unknown plugin") };
        let Some(file) = inside(Path::new(&info.dir), &percent_decode(path)) else { return plain(403, b"") };
        match std::fs::read(&file) {
            Ok(body) => Asset { status: 200, mime: mime(&file), body, cache: "no-store" },
            Err(_) => plain(404, b""),
        }
    }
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
pub fn poll_spec(key: String, spec: WatchSpec, has: impl Fn(&str) -> bool) -> Result<PollSpec, String> {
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

/// Delivers a sample to the client that subscribed: `(client, { host, key, value | error })`.
pub type PollSink = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// Subscriptions of every section, per machine and client. Local ones run in `local`; remote ones
/// are sent whole to the host's worker, which samples next to the data and pushes changes back
/// (the transport passes them to [`Polls::deliver`]).
pub struct Polls {
    local: Poller,
    specs: Mutex<HashMap<Option<String>, BTreeMap<String, PollSpec>>>,
    sink: PollSink,
}

impl Polls {
    pub fn new(local: Arc<dyn Workspace>, sink: PollSink) -> Self {
        let to_client = sink.clone();
        let emit: Emit = Arc::new(move |key, result| deliver(&to_client, None, key, result));
        Self { local: Poller::new(local, emit), specs: Mutex::default(), sink }
    }

    /// A sample pushed by an SSH host's worker.
    pub fn deliver(&self, host: Option<&str>, key: &str, result: PollResult) {
        deliver(&self.sink, host, key, result);
    }

    fn update(&self, ws: &HostWorkspaces, host: Option<String>, change: impl FnOnce(&mut BTreeMap<String, PollSpec>)) -> Result<(), String> {
        let specs: Vec<PollSpec> = {
            let mut all = lock(&self.specs);
            let set = all.entry(host.clone()).or_default();
            change(set);
            set.values().cloned().collect()
        };
        match remote_host(host.as_deref()) {
            None => {
                self.local.set(specs);
                Ok(())
            }
            Some(h) => ws.send(h, RpcRequest::Poll { specs }),
        }
    }

    pub fn watch(&self, ws: &HostWorkspaces, host: Option<String>, spec: PollSpec) -> Result<(), String> {
        self.update(ws, host, |set| {
            set.insert(spec.key.clone(), spec);
        })
    }

    pub fn unwatch(&self, ws: &HostWorkspaces, host: Option<String>, key: &str) -> Result<(), String> {
        self.update(ws, host, |set| {
            set.remove(key);
        })
    }

    /// A client that left cannot unsubscribe: drop its samplers here and on every host.
    pub fn forget(&self, ws: &HostWorkspaces, client: &str) {
        let prefix = format!("{client}|");
        let hosts: Vec<Option<String>> = lock(&self.specs).keys().cloned().collect();
        for host in hosts {
            let _ = self.update(ws, host, |set| set.retain(|k, _| !k.starts_with(&prefix)));
        }
    }

    #[cfg(test)]
    fn keys(&self, host: Option<&str>) -> Vec<String> {
        lock(&self.specs).get(&host.map(str::to_owned)).map(|s| s.keys().cloned().collect()).unwrap_or_default()
    }
}

/// Subscriptions are per client (`<client>|<plugin>/<key>`): each window or browser gets its own
/// first sample, and closing a section in one never stops it in another.
pub fn poll_key(client: &str, id: &str, key: &str) -> String {
    format!("{client}|{id}/{key}")
}

fn deliver(sink: &PollSink, host: Option<&str>, key: &str, result: PollResult) {
    let Some((client, key)) = key.split_once('|') else { return };
    let payload = match result {
        Ok(reply) => json!({ "host": host, "key": key, "value": reply.to_json() }),
        Err(error) => json!({ "host": host, "key": key, "error": error }),
    };
    sink(client, payload);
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
    fn poll_keys_are_scoped_to_their_client() {
        assert_eq!(poll_key("main", "docker-monitor", "ps"), "main|docker-monitor/ps");
        assert_ne!(poll_key("main", "d", "ps"), poll_key("7", "d", "ps"));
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

    #[test]
    fn a_client_that_leaves_drops_only_its_own_samplers() {
        let local: Arc<capy_rpc::local::LocalWorkspace> = Arc::new(capy_rpc::local::LocalWorkspace::new(std::time::Duration::from_secs(5)));
        let ws = HostWorkspaces::new(local.clone(), None);
        let polls = Polls::new(local, Arc::new(|_, _| {}));
        let spec = |client: &str| PollSpec { key: poll_key(client, "d", "ps"), call: Call::SysPorts {}, every_ms: 60_000, wake: None };
        polls.watch(&ws, None, spec("1")).unwrap();
        polls.watch(&ws, None, spec("2")).unwrap();
        polls.forget(&ws, "1");
        assert_eq!(polls.keys(None), vec![poll_key("2", "d", "ps")]);
    }

    #[test]
    fn assets_are_served_from_inside_the_plugin_folder_only() {
        let root = std::env::temp_dir().join(format!("capy-plugin-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let demo = root.join("user/demo");
        std::fs::create_dir_all(&demo).unwrap();
        std::fs::write(demo.join("plugin.json"), r#"{ "id": "demo" }"#).unwrap();
        std::fs::write(demo.join("index.js"), "export default 1;").unwrap();
        std::fs::write(root.join("user/secret.txt"), "no").unwrap();
        let plugins = Plugins::new(root.join("builtin"), root.join("user"));
        let ok = plugins.asset("demo", "/index.js", None);
        assert_eq!((ok.status, ok.mime, ok.body.as_slice()), (200, "text/javascript", b"export default 1;".as_slice()));
        assert_eq!(plugins.asset("demo", "/../secret.txt", None).status, 403);
        assert_eq!(plugins.asset("demo", "/%2e%2e/secret.txt", None).status, 403, "decoded before the check");
        assert_eq!(plugins.asset("nope", "/index.js", None).status, 404);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn app_icons_are_looked_up_by_name_never_by_path() {
        let plugins = Plugins::new(std::env::temp_dir().join("capy-no-builtins"), std::env::temp_dir().join("capy-no-user-plugins"));
        // A real, lowercase SVG outside any icon theme: before the fix it was served.
        let probe = format!("/tmp/capy-icon-probe-{}.svg", std::process::id());
        std::fs::write(&probe, "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        let encoded = probe.replace('/', "%2F");
        for (program, query) in [(encoded.clone(), None), ("..%2F..%2Fa.png".to_owned(), None), (".hidden".to_owned(), None), ("code".to_owned(), Some(format!("name={encoded}")))] {
            assert_eq!(plugins.asset(APP_ICON_HOST, &format!("/{program}"), query.as_deref()).status, 404, "{program} {query:?}");
        }
        let _ = std::fs::remove_file(&probe);
        assert!(icon_key("code") && icon_key("Visual Studio Code") && !icon_key("a\0b"));
    }
}
