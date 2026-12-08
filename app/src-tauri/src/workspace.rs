//! Picks the workspace a command runs on: this machine, or the SSH host of the space. Commands
//! code against `capy_rpc::Workspace` once and work in both. The choice itself lives in
//! `capy_host::HostWorkspaces`, shared with the commands that moved there (D42).

use std::sync::Arc;

use capy_core::search::Options;
use capy_host::{Channel, HostWorkspaces, RemoteHosts};
use capy_rpc::local::LocalWorkspace;
use capy_rpc::ops::RemoteWorkspace;
use capy_rpc::{RpcRequest, Workspace};
use tauri::State;

use crate::remote::RemotePool;

impl RemoteHosts for RemotePool {
    fn workspace(&self, host: &str) -> Result<Arc<dyn Workspace>, String> {
        Ok(Arc::new(RemoteWorkspace(self.worker(host)?.rpc())))
    }

    fn send(&self, host: &str, msg: RpcRequest) -> Result<(), String> {
        self.worker(host)?.send(msg)
    }

    fn start_search(&self, host: &str, id: u64, root: String, query: String, options: Options, events: Channel) -> Result<(), String> {
        self.worker(host)?.start_search(id, root, query, options, events)
    }

    fn cancel_search(&self, host: &str) {
        if let Ok(worker) = self.worker(host) {
            worker.cancel_search();
        }
    }
}

pub struct Workspaces(pub Arc<HostWorkspaces>);

impl Workspaces {
    pub fn new(remotes: Arc<RemotePool>) -> Self {
        let local = Arc::new(LocalWorkspace::new(capy_host::state::LOCAL_EXEC_TIMEOUT));
        Self(Arc::new(HostWorkspaces::new(local, Some(remotes))))
    }

    pub fn local(&self) -> Arc<LocalWorkspace> {
        self.0.local.clone()
    }

    pub fn get(&self, host: Option<&str>) -> Result<Arc<dyn Workspace>, String> {
        self.0.get(host)
    }
}

/// Runs `op` on the workspace of `host` off the async runtime (local ops touch disk and spawn
/// processes; remote ones wait on the network).
pub async fn on<T: Send + 'static>(
    workspaces: &State<'_, Workspaces>,
    host: Option<String>,
    op: impl FnOnce(&dyn Workspace) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let ws = workspaces.get(host.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || op(&*ws)).await.map_err(|e| e.to_string())?
}
