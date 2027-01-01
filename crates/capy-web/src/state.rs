//! What `capy-web` serves: the shared commands of `capy-host` (D42) over one `HostState`, plus the
//! connected browsers, which receive the app events (`fs-changed`, `git-changed`, …).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};

use capy_core::backups::Backups;
use capy_core::browser::Pool;
use capy_core::config::ConfigStore;
use capy_core::fs::DirWatcher;
use capy_core::state::StateStore;
use capy_core::notices::Notices;
use capy_core::screens::Screens;
use capy_core::web_devices::Devices;
use capy_host::daemon::DaemonPool;
use capy_host::plugins::{Asset, Plugins, PollSink, Polls};
use capy_host::{HostState, HostWorkspaces, RepoWatcher, SharedWatcher};
use capy_rpc::local::LocalWorkspace;
use serde_json::{json, Value};

use crate::sessions::{Sessions, SignedIn};

/// Bumped when the browser ↔ `capy-web` messages change; the UI reloads on a mismatch.
pub const WEB_PROTOCOL_VERSION: u32 = 1;

pub type WsClientId = u64;

const LOCK_FILE: &str = ".lock";
const OTK_TTL: std::time::Duration = std::time::Duration::from_secs(60);
const MAX_OTKS: usize = 8;

fn shared_lock(dir: &Path) -> Option<std::fs::File> {
    use std::os::fd::AsRawFd;
    std::fs::create_dir_all(dir).ok()?;
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(LOCK_FILE)).ok()?;
    // SAFETY: flock on the descriptor just opened.
    (unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_SH) } == 0).then_some(file)
}

pub enum WsOut {
    Text(String),
    Binary(Vec<u8>),
}

type Clients = Arc<Mutex<HashMap<WsClientId, Sender<WsOut>>>>;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct WebState {
    host: HostState,
    socket: PathBuf,
    clients: Clients,
    /// The linked browsers (D75) and the keys of `/capy-plugin/<key>/…` and `/capy-upload/<key>`,
    /// handed out only in the `hello` (after the token): plugin files are fetched by
    /// `<script>`/`<img>`, which cannot carry the token, and a cookie would leak to every
    /// 127.0.0.1 port. Random per run.
    sessions: Sessions,
    /// This browser state's own folder (`state_dir/web`), wiped on shutdown.
    web_dir: PathBuf,
    /// The screens of the browsers connected here (D77).
    screens: Arc<Screens>,
    /// Folders this run uploaded for agents, deleted on shutdown.
    uploads: Mutex<Vec<PathBuf>>,
    /// One-time codes the desktop hands out to open a browser without the token on a command
    /// line (`#otk=…`): each works once, within OTK_TTL.
    /// Each with the run token it was given with.
    otks: Mutex<Vec<(String, std::time::Instant, u64)>>,
    /// The one origin requests may come from, pinned by the desktop for the medium the user
    /// chose (`--origin`, then `origin <url>` on stdin); None for a standalone capy-web.
    origin: Mutex<Option<String>>,
    /// Bumped on every change of `origin`: connections from before it close.
    origin_generation: std::sync::atomic::AtomicU64,
    /// Shared lock on `web_dir/.lock` for this run, so cleanup can tell whether it is alone.
    instance_lock: Option<std::fs::File>,
    _config_watcher: Option<notify::RecommendedWatcher>,
}

impl WebState {
    /// `state_dir` is capy's; the browser keeps its layout and hot-exit backups in `web/` inside
    /// it, so a desktop window and a browser open at once never overwrite each other's (D43).
    pub fn new(socket: PathBuf, config_dir: PathBuf, state_dir: PathBuf) -> Arc<Self> {
        let screens = state_dir.join("screens");
        Self::with_screens(socket, config_dir, state_dir, screens)
    }

    /// Like [`Self::new`], with the screens of its browsers other processes must see.
    pub fn with_screens(socket: PathBuf, config_dir: PathBuf, state_dir: PathBuf, screens_dir: PathBuf) -> Arc<Self> {
        let screens = Arc::new(Screens::new(screens_dir));
        let sessions = Sessions::new(Arc::new(Devices::new(&state_dir)));
        let capy_dir = state_dir;
        let state_dir = capy_dir.join("web");
        let clients: Clients = Arc::default();
        let plugins = Arc::new(Plugins::new(state_dir.join("plugins"), config_dir.join("plugins")));
        let config = ConfigStore::new(config_dir);
        let c = clients.clone();
        let config_watcher = config.watch(move |name| broadcast(&c, "config-changed", json!(name))).ok();
        let c = clients.clone();
        let dir_watcher = DirWatcher::new(move |dir, _| broadcast(&c, "fs-changed", json!(dir.to_string_lossy()))).ok();
        let c = clients.clone();
        let open_files = DirWatcher::new(move |_, path| broadcast(&c, "file-changed", json!(path.to_string_lossy()))).ok();
        let c = clients.clone();
        let repo_watcher = DirWatcher::with_limit(capy_core::git::MAX_WATCHED_DIRS, move |_, path| {
            if capy_core::git::is_relevant_change(path) {
                broadcast(&c, "git-changed", Value::Null);
            }
        })
        .ok();
        let local = Arc::new(LocalWorkspace::new(capy_host::state::LOCAL_EXEC_TIMEOUT));
        let c = clients.clone();
        let sink: PollSink = Arc::new(move |client, payload| send_event(&c, client, "plugin-poll", payload));
        let polls = Arc::new(Polls::new(local.clone(), sink));
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into());
        let host = HostState {
            workspaces: Arc::new(HostWorkspaces::new(local, None)),
            daemons: DaemonPool::with_socket(socket.clone()),
            repo_watcher: Arc::new(RepoWatcher::new(repo_watcher)),
            searches: Arc::default(),
            state: Arc::new(StateStore::new(state_dir.clone())),
            info: json!({
                "version": env!("CARGO_PKG_VERSION"),
                "gpuCompositing": true,
                "home": home.to_string_lossy(),
                "isRelease": option_env!("CAPY_RELEASE").is_some(),
            }),
            dir_watcher: Arc::new(SharedWatcher::new(dir_watcher)),
            open_files: Arc::new(SharedWatcher::new(open_files)),
            client: "".into(),
            plugins,
            polls,
            backups: Arc::new(Backups::new(state_dir.join("backups"))),
            config: Arc::new(config),
            home,
            notices: Arc::new(Notices::new(&capy_dir)),
            web_devices: sessions.devices.clone(),
            web_device: None,
            screens: Some(screens.clone()),
            browsers: Pool::new(capy_dir.join("browser")),
        };
        Arc::new(Self { host, socket, clients, sessions, web_dir: state_dir.clone(), screens, uploads: Mutex::default(), otks: Mutex::default(), origin: Mutex::default(), origin_generation: Default::default(), instance_lock: shared_lock(&state_dir), _config_watcher: config_watcher })
    }

    /// A browser connected (and sent the token): it gets the `hello` first, then app events. It
    /// has its own connection to `capyd` (so the daemon sees one client per browser, D40), its
    /// own searches and its own watch sets; the rest is shared.
    pub fn connect(&self, id: WsClientId, tx: Sender<WsOut>, signed: &SignedIn) -> Arc<HostState> {
        let mut hello = self.hello(signed.device.as_deref());
        for (name, value) in signed.extra.as_object().into_iter().flatten() {
            hello[name] = value.clone();
        }
        let _ = tx.send(WsOut::Text(hello.to_string()));
        lock(&self.clients).insert(id, tx);
        Arc::new(HostState {
            daemons: DaemonPool::with_socket(self.socket.clone()),
            searches: Arc::default(),
            client: id.to_string().into(),
            web_device: signed.device.as_deref().map(Into::into),
            ..self.host.clone()
        })
    }

    /// The browser left: its `capyd` connection closes, so the daemon drops its sizes and views,
    /// and the folders only it watched stop being watched.
    pub fn disconnect(&self, id: WsClientId, host: &HostState) {
        lock(&self.clients).remove(&id);
        host.daemons.close();
        host.dir_watcher.forget(&host.client);
        host.open_files.forget(&host.client);
        host.repo_watcher.forget(&host.client);
        host.polls.forget(&host.workspaces, &host.client);
        self.screens.forget(&host.client);
        host.browsers.leave(&format!("{}/", host.client));
    }

    pub fn sessions(&self) -> &Sessions {
        &self.sessions
    }

    pub fn screens_dir(&self) -> &Path {
        self.screens.dir()
    }

    /// The pinned origin, if any.
    pub fn origin(&self) -> Option<String> {
        lock(&self.origin).clone()
    }

    pub fn origin_generation(&self) -> u64 {
        self.origin_generation.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Pins the origin requests must come from (`scheme://host[:port]`). Every open connection
    /// is woken and closes, so a browser on the medium left behind keeps nothing.
    pub fn pin_origin(&self, url: &str) -> bool {
        let Some(origin) = capy_core::tunnel::origin_of(url) else { return false };
        let mut current = lock(&self.origin);
        if current.as_deref() == Some(origin.as_str()) {
            return true;
        }
        *current = Some(origin);
        drop(current);
        // A code of the address of before, which was in a command line, is not for this one.
        lock(&self.otks).clear();
        self.origin_generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        for tx in lock(&self.clients).values() {
            let _ = tx.send(WsOut::Text(json!({ "type": "bye" }).to_string()));
        }
        true
    }

    /// A plugin file or app icon (`/capy-plugin/<key>/<id>/<path>`), if `key` is this run's.
    pub fn plugin_asset(&self, key: &str, id: &str, path: &str, query: Option<&str>) -> Option<Asset> {
        self.sessions.is_key(key).then(|| self.host.plugins.asset(id, path, query))
    }

    /// Accepts a one-time code (from the desktop, through stdin). Codes are long random tokens;
    /// a few at most are kept.
    pub fn add_otk(&self, code: &str) -> bool {
        if code.len() < 32 || code.len() > 128 || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
            return false;
        }
        let (run, _) = self.sessions.run();
        let mut otks = lock(&self.otks);
        otks.retain(|(_, at, _)| at.elapsed() < OTK_TTL);
        if otks.len() >= MAX_OTKS {
            otks.remove(0);
        }
        otks.push((code.to_owned(), std::time::Instant::now(), run));
        true
    }

    /// Spends a one-time code: true once, if it was handed out less than OTK_TTL ago.
    pub fn take_otk(&self, code: &str, run: u64) -> bool {
        let mut otks = lock(&self.otks);
        otks.retain(|(_, at, of)| at.elapsed() < OTK_TTL && *of == run);
        match otks.iter().position(|(c, _, _)| crate::auth::ct_eq(c, code)) {
            Some(i) => {
                otks.remove(i);
                true
            }
            None => false,
        }
    }

    /// Whether `key` is this run's upload key: checked before reading any body, so a client
    /// without it cannot make capy-web hold 20 MiB per connection.
    pub fn upload_key_ok(&self, key: &str) -> bool {
        self.sessions.is_key(key)
    }

    /// A file a browser hands to an agent (`POST /capy-upload/<key>?name=…`), if `key` is this
    /// run's: written under /tmp/capy-prompts and answered with its path.
    pub fn upload(&self, key: &str, name: &str, bytes: Vec<u8>) -> Option<Result<String, String>> {
        if !self.sessions.is_key(key) {
            return None;
        }
        let result = capy_host::upload::stage_upload(&self.host, None, name, bytes);
        if let Ok(path) = &result {
            // `<root>/upload-<time>/assets/<name>`: the folder is the export.
            if let Some(dir) = Path::new(path).parent().and_then(|p| p.parent()) {
                lock(&self.uploads).push(dir.to_path_buf());
            }
        }
        Some(result)
    }

    /// What capy-web leaves behind, removed when it stops: this run's uploads and the browser's
    /// own state (`state_dir/web`: layout, view, plugin copies). Backups of unsaved browser
    /// buffers are never deleted (only their folder, when empty), so stopping never loses work.
    /// The state is shared with any other capy-web running for this user: while one is, only the
    /// uploads go. The Spaces and terminals are the machine's and stay. Returns the backups kept.
    pub fn cleanup(&self) -> usize {
        self.screens.close();
        self.host.browsers.shutdown();
        for dir in lock(&self.uploads).drain(..) {
            let _ = std::fs::remove_dir_all(dir);
        }
        let backups = self.web_dir.join("backups");
        let kept = std::fs::read_dir(&backups).map(|d| d.flatten().count()).unwrap_or(0);
        if !self.alone() {
            return kept;
        }
        for entry in std::fs::read_dir(&self.web_dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path == backups || path.file_name().is_some_and(|n| n == LOCK_FILE) {
                continue;
            }
            let _ = if entry.file_type().is_ok_and(|t| t.is_dir()) { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        }
        // Fails while it holds anything (a backup written just now included).
        let _ = std::fs::remove_dir(&backups);
        self.share();
        kept
    }

    /// Back to the shared lock after cleaning up alone (a new instance may start again).
    fn share(&self) {
        use std::os::fd::AsRawFd;
        if let Some(file) = &self.instance_lock {
            // SAFETY: flock on a descriptor we own.
            unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_SH) };
        }
    }

    /// Whether no other capy-web holds the state: each takes a shared lock for its whole run.
    fn alone(&self) -> bool {
        use std::os::fd::AsRawFd;
        let Some(file) = &self.instance_lock else { return false };
        // SAFETY: flock on a descriptor we own; upgrading fails while another instance holds it.
        unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
    }

    /// What this server offers, so the UI hides the rest (SSH, notes, updates, window controls).
    fn hello(&self, device: Option<&str>) -> Value {
        let key = self.sessions.key(device);
        json!({
            "type": "hello",
            "webProtocolVersion": WEB_PROTOCOL_VERSION,
            "features": { "ssh": false, "notes": false, "updates": false, "window": false, "plugins": true, "desktopNotifications": false, "agentPanels": true, "webPanels": true },
            "pluginBase": format!("/capy-plugin/{key}"),
            "uploadUrl": format!("/capy-upload/{key}"),
        })
    }
}

/// An app event to one browser (`client` is its id as `HostState::client` spells it).
fn send_event(clients: &Clients, client: &str, event: &str, payload: Value) {
    let Ok(id) = client.parse::<WsClientId>() else { return };
    if let Some(tx) = lock(clients).get(&id) {
        let _ = tx.send(WsOut::Text(json!({ "type": "event", "event": event, "payload": payload }).to_string()));
    }
}

fn broadcast(clients: &Clients, event: &str, payload: Value) {
    let msg = json!({ "type": "event", "event": event, "payload": payload }).to_string();
    for tx in lock(clients).values() {
        let _ = tx.send(WsOut::Text(msg.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("capy-web-state-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn stopping_removes_uploads_and_browser_state_but_keeps_unsaved_work() {
        let root = tmp("cleanup");
        let state = WebState::new(root.join("none.sock"), root.join("config"), root.join("state"));
        let web = root.join("state/web");
        std::fs::write(web.join("workspace.json"), "{}").unwrap();
        let path = state.upload(&state.sessions.key(None), "a.png", b"x".to_vec()).unwrap().unwrap();
        let upload_dir = Path::new(&path).parent().unwrap().parent().unwrap().to_path_buf();
        assert!(upload_dir.is_dir());

        assert_eq!(state.cleanup(), 0);
        assert!(!upload_dir.exists(), "this run's uploads are gone");
        assert!(!web.join("workspace.json").exists(), "and the browser's own state");

        std::fs::create_dir_all(web.join("backups")).unwrap();
        std::fs::write(web.join("backups/p1.json"), "{}").unwrap();
        std::fs::write(web.join("workspace.json"), "{}").unwrap();
        assert_eq!(state.cleanup(), 1);
        assert!(web.join("backups/p1.json").is_file(), "unsaved buffers are never dropped");
        assert!(!web.join("workspace.json").exists());

        // Another capy-web running on the same state: only this run's uploads go.
        let other = WebState::new(root.join("none.sock"), root.join("config"), root.join("state"));
        std::fs::write(web.join("workspace.json"), "{}").unwrap();
        state.cleanup();
        assert!(web.join("workspace.json").is_file(), "the other instance's live state stays");
        drop(other);
        let _ = std::fs::remove_dir_all(&root);
    }
}
