//! Picks the workspace a command runs on: this machine, or the SSH host of the space. Commands
//! code against `capy_rpc::Workspace` once and work in both.

use std::sync::Arc;

use capy_rpc::local::LocalWorkspace;
use capy_rpc::ops::RemoteWorkspace;
use capy_rpc::Workspace;
use tauri::State;

use crate::remote::RemotePool;

/// Plugin commands run by the UI may take long (`node` parsing logs); the remote worker uses a
/// shorter cap to answer before the RPC timeout.
const LOCAL_EXEC_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

pub struct Workspaces {
    pub local: Arc<LocalWorkspace>,
    remotes: Arc<RemotePool>,
}

impl Workspaces {
    pub fn new(remotes: Arc<RemotePool>) -> Self {
        Self { local: Arc::new(LocalWorkspace::new(LOCAL_EXEC_TIMEOUT)), remotes }
    }

    pub fn get(&self, host: Option<&str>) -> Result<Arc<dyn Workspace>, String> {
        match host.filter(|h| !h.is_empty()) {
            None => Ok(self.local.clone()),
            Some(h) => Ok(Arc::new(RemoteWorkspace(self.remotes.worker(h)?.rpc()))),
        }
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
