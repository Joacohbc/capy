//! Sidebar plugins: listing, `exec`/`system` calls and `capy.watch` subscriptions, each checked
//! against the permissions the plugin declared (.docs/plugins.md).

use capy_core::exec::ExecResult;
use capy_core::sysinfo::{Port, Snapshot};

use crate::plugins::{poll_key, poll_spec, target_host, PluginInfo, WatchSpec};
use crate::state::HostState;

pub fn plugins_list(st: &HostState) -> Result<Vec<PluginInfo>, String> {
    Ok(st.plugins.all().into_values().collect())
}

/// Runs `argv` (never through a shell) if the plugin declared `exec:<program>`, locally or on
/// the space's host (see [`target_host`]).
pub fn plugin_exec(st: &HostState, id: String, argv: Vec<String>, cwd: Option<String>, host: Option<String>) -> Result<ExecResult, String> {
    let program = argv.first().ok_or("argv vacío")?;
    let base = program.rsplit('/').next().unwrap_or(program);
    let info = st.plugins.require(&id, &format!("exec:{base}"))?;
    st.workspaces.run(target_host(&info.manifest, host), move |w| w.exec(argv, cwd))
}

pub fn sys_snapshot(st: &HostState, id: String, host: Option<String>) -> Result<Snapshot, String> {
    let info = st.plugins.require(&id, "system")?;
    st.workspaces.run(target_host(&info.manifest, host), |w| w.sys_snapshot())
}

pub fn sys_ports(st: &HostState, id: String, host: Option<String>) -> Result<Vec<Port>, String> {
    let info = st.plugins.require(&id, "system")?;
    st.workspaces.run(target_host(&info.manifest, host), |w| w.sys_ports())
}

/// Subscribes this client to periodic samples (`plugin-poll` events).
pub fn plugin_watch(st: &HostState, id: String, key: String, spec: WatchSpec, host: Option<String>) -> Result<(), String> {
    let info = st.plugins.get(&id)?;
    let spec = poll_spec(poll_key(&st.client, &id, &key), spec, |perm| info.manifest.permissions.iter().any(|p| p == perm))?;
    st.polls.watch(&st.workspaces, target_host(&info.manifest, host), spec)
}

pub fn plugin_unwatch(st: &HostState, id: String, key: String, host: Option<String>) -> Result<(), String> {
    let info = st.plugins.get(&id)?;
    st.polls.unwatch(&st.workspaces, target_host(&info.manifest, host), &poll_key(&st.client, &id, &key))
}
