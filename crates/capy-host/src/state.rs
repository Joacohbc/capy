//! What the shared commands run against, built once by each transport.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use capy_core::backups::Backups;
use capy_core::config::ConfigStore;
use capy_core::fs::DirWatcher;
use capy_rpc::local::LocalWorkspace;
use capy_rpc::{RpcRequest, Workspace};

/// Plugin commands run by the UI may take long (`node` parsing logs); the remote worker uses a
/// shorter cap to answer before the RPC timeout.
pub const LOCAL_EXEC_TIMEOUT: Duration = Duration::from_secs(60);

/// SSH hosts of remote Spaces. Only the desktop has them (askpass, `ControlMaster`); a transport
/// without them passes `None` and commands for a `host` fail with a clear message.
pub trait RemoteHosts: Send + Sync {
    fn workspace(&self, host: &str) -> Result<Arc<dyn Workspace>, String>;
    /// Fire-and-forget subscription changes (`FsWatch`, `FileWatch`, …) to the host's worker.
    fn send(&self, host: &str, msg: RpcRequest) -> Result<(), String>;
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

pub struct HostState {
    pub workspaces: Arc<HostWorkspaces>,
    /// Explorer folders; `None` when inotify is unavailable.
    pub dir_watcher: Option<DirWatcher>,
    /// Folders of open files, kept apart from the explorer's.
    pub open_files: Option<DirWatcher>,
    pub backups: Backups,
    pub config: ConfigStore,
    pub home: PathBuf,
}
