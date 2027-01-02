//! What the shared commands run against, built once by each transport.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use capy_core::notices::Notices;
use capy_core::web_devices::Devices;
use capy_core::backups::Backups;
use capy_core::config::ConfigStore;
use capy_core::fs::DirWatcher;
use capy_core::search::Options;
use capy_core::state::StateStore;
use capy_rpc::local::LocalWorkspace;
use capy_rpc::{RpcRequest, Workspace};
use serde_json::Value;

use crate::daemon::DaemonPool;
use crate::Channel;

/// Plugin commands run by the UI may take long (`node` parsing logs); the remote worker uses a
/// shorter cap to answer before the RPC timeout.
pub const LOCAL_EXEC_TIMEOUT: Duration = Duration::from_secs(60);

/// SSH hosts of remote Spaces. Only the desktop has them (askpass, `ControlMaster`); a transport
/// without them passes `None` and commands for a `host` fail with a clear message.
pub trait RemoteHosts: Send + Sync {
    fn workspace(&self, host: &str) -> Result<Arc<dyn Workspace>, String>;
    /// Fire-and-forget subscription changes (`FsWatch`, `FileWatch`, …) to the host's worker.
    fn send(&self, host: &str, msg: RpcRequest) -> Result<(), String>;
    /// Starts a search on the host's worker; its results go to `events` until the next one starts.
    fn start_search(&self, host: &str, id: u64, root: String, query: String, options: Options, events: Channel) -> Result<(), String>;
    fn cancel_search(&self, host: &str);
}

/// Picks the workspace a command runs on: this machine, or the SSH host of the Space.
pub struct HostWorkspaces {
    pub local: Arc<LocalWorkspace>,
    remotes: Option<Arc<dyn RemoteHosts>>,
}

impl HostWorkspaces {
    pub fn new(local: Arc<LocalWorkspace>, remotes: Option<Arc<dyn RemoteHosts>>) -> Self {
        Self { local, remotes }
    }

    pub fn get(&self, host: Option<&str>) -> Result<Arc<dyn Workspace>, String> {
        match remote_host(host) {
            None => Ok(self.local.clone()),
            Some(h) => self.remotes()?.workspace(h),
        }
    }

    pub fn send(&self, host: &str, msg: RpcRequest) -> Result<(), String> {
        self.remotes()?.send(host, msg)
    }

    pub fn start_search(&self, host: &str, id: u64, root: String, query: String, options: Options, events: Channel) -> Result<(), String> {
        self.remotes()?.start_search(host, id, root, query, options, events)
    }

    pub fn cancel_search(&self, host: &str) {
        if let Ok(remotes) = self.remotes() {
            remotes.cancel_search(host);
        }
    }

    /// Runs `op` on the workspace of `host` on the calling thread (it may block on disk or network).
    pub fn run<T>(&self, host: Option<String>, op: impl FnOnce(&dyn Workspace) -> Result<T, String>) -> Result<T, String> {
        op(&*self.get(host.as_deref())?)
    }

    fn remotes(&self) -> Result<&Arc<dyn RemoteHosts>, String> {
        self.remotes.as_ref().ok_or_else(|| "los espacios SSH no están disponibles en este cliente".to_string())
    }
}

/// An empty host means this machine, as the UI sends it.
pub fn remote_host(host: Option<&str>) -> Option<&str> {
    host.filter(|h| !h.is_empty())
}

/// Locks, recovering the data of a poisoned mutex (a panicking holder must not wedge the app).
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One watcher shared by every client of a transport: each client sets its own folders and the
/// watcher follows their union, so one browser tab never drops another's watches.
pub struct SharedWatcher {
    watcher: DirWatcher,
    sets: Mutex<HashMap<String, Vec<PathBuf>>>,
}

impl SharedWatcher {
    pub fn new(watcher: DirWatcher) -> Self {
        Self { watcher, sets: Mutex::default() }
    }

    /// Replaces `client`'s folders and returns what is watched now.
    pub fn set(&self, client: &str, dirs: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut sets = lock(&self.sets);
        if dirs.is_empty() {
            sets.remove(client);
        } else {
            sets.insert(client.to_owned(), dirs);
        }
        self.apply(&sets)
    }

    /// False also when inotify had no instance left.
    pub fn is_watching(&self) -> bool {
        self.watcher.count() > 0
    }

    /// A client that left: its folders stop being watched (unless another client has them).
    pub fn forget(&self, client: &str) -> Vec<PathBuf> {
        self.set(client, Vec::new())
    }

    fn apply(&self, sets: &HashMap<String, Vec<PathBuf>>) -> Vec<PathBuf> {
        let mut union: Vec<PathBuf> = sets.values().flatten().cloned().collect();
        union.sort();
        union.dedup();
        self.watcher.set(&union);
        union
    }
}

/// Watches the active repositories of every client; `roots` remembers each client's last set to
/// avoid re-walking it.
pub struct RepoWatcher {
    pub watch: SharedWatcher,
    pub roots: Mutex<HashMap<String, Vec<PathBuf>>>,
}

impl RepoWatcher {
    pub fn new(watcher: DirWatcher) -> Self {
        Self { watch: SharedWatcher::new(watcher), roots: Mutex::default() }
    }

    pub fn forget(&self, client: &str) {
        lock(&self.roots).remove(client);
        self.watch.forget(client);
    }
}

/// Running local searches by id, to cancel them.
pub type Searches = Mutex<HashMap<u64, Arc<AtomicBool>>>;

/// Cheap to clone: a transport with several clients (`capy-web`) gives each its own `daemons`
/// and `searches` and shares the rest.
#[derive(Clone)]
pub struct HostState {
    pub workspaces: Arc<HostWorkspaces>,
    pub daemons: Arc<DaemonPool>,
    /// Git folders of the open repositories (`git-changed`).
    pub repo_watcher: Arc<RepoWatcher>,
    pub searches: Arc<Searches>,
    pub state: Arc<StateStore>,
    /// What `app_info` answers: version, `home` and display facts only the transport knows.
    pub info: Value,
    /// Explorer folders.
    pub dir_watcher: Arc<SharedWatcher>,
    /// Folders of open files, kept apart from the explorer's.
    pub open_files: Arc<SharedWatcher>,
    /// Who is calling: subscriptions shared between clients (watches, plugin polls) are kept per
    /// client. The desktop's only window is `main`; `capy-web` numbers its browsers.
    pub client: Arc<str>,
    pub plugins: Arc<crate::plugins::Plugins>,
    /// Plugin samplers of every client, keyed `<client>|<plugin>/<key>`.
    pub polls: Arc<crate::plugins::Polls>,
    pub backups: Arc<Backups>,
    pub config: Arc<ConfigStore>,
    pub home: PathBuf,
    /// What the agents told the user last (D76).
    pub notices: Arc<Notices>,
    /// The browsers that may open this machine (D75), the same list for every process.
    pub web_devices: Arc<Devices>,
    /// The one that is calling. None: the desktop, or a browser that entered with the token of the run.
    pub web_device: Option<Arc<str>>,
    /// The screens of the browsers of this process. None on the desktop.
    pub screens: Option<Arc<capy_core::screens::Screens>>,
    /// The browser panels of this process, by panel id.
    pub browsers: Arc<capy_core::browser::Pool>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_watcher_follows_the_union_of_its_clients() {
        let w = SharedWatcher::new(DirWatcher::new(|_, _| {}));
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(w.set("1", vec![p("/a"), p("/b")]), vec![p("/a"), p("/b")]);
        assert_eq!(w.set("2", vec![p("/b"), p("/c")]), vec![p("/a"), p("/b"), p("/c")]);
        assert_eq!(w.set("1", vec![p("/d")]), vec![p("/b"), p("/c"), p("/d")], "a client replaces only its own set");
        assert_eq!(w.forget("2"), vec![p("/d")]);
        assert_eq!(w.set("1", vec![]), Vec::<PathBuf>::new());
    }
}
