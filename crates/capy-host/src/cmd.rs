//! Bodies of the shared commands ([`crate::host_commands!`]). Blocking: each transport runs them
//! off its event loop.
// Signatures mirror the UI's arguments one to one.
#![allow(clippy::too_many_arguments)]

use std::path::PathBuf;

use capy_core::backups::Turn;
use capy_core::agent_files::AgentFile;
use capy_core::files::{ReadError, TextFile, Version, WriteOutcome};
use capy_core::fs::Listing;
use capy_core::index::Results as IndexResults;
use capy_core::theme;
use capy_rpc::RpcRequest;
use serde_json::Value;

use crate::state::{remote_host, HostState};

mod app;
mod browser;
mod git;
mod handoff;
mod plugins;
mod question;
mod search;
mod terminal;

pub use app::*;
pub use browser::*;
pub use git::*;
pub use handoff::*;
pub use plugins::*;
pub use question::*;
pub use search::*;
pub use terminal::*;

pub fn fs_list(st: &HostState, path: String, host: Option<String>) -> Result<Listing, String> {
    st.workspaces.run(host, move |w| w.fs_list(path))
}

pub fn fs_create(st: &HostState, parent: String, relative: String, dir: bool, host: Option<String>) -> Result<String, String> {
    st.workspaces.run(host, move |w| w.fs_create(parent, relative, dir))
}

pub fn fs_rename(st: &HostState, path: String, new_name: String, host: Option<String>) -> Result<String, String> {
    st.workspaces.run(host, move |w| w.fs_rename(path, new_name))
}

pub fn fs_trash(st: &HostState, path: String, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.fs_trash(path))
}

/// Best effort, like every watch: a host that is not connected yet re-subscribes on connect.
pub fn fs_watch(st: &HostState, dirs: Vec<String>, host: Option<String>) -> Result<(), String> {
    match remote_host(host.as_deref()) {
        None => {
            st.dir_watcher.set(&st.client, dirs.into_iter().map(PathBuf::from).collect());
        }
        Some(h) => {
            let _ = st.workspaces.send(h, RpcRequest::FsWatch { dirs });
        }
    }
    Ok(())
}

pub fn theme_load(st: &HostState, value: String) -> Result<Value, String> {
    let path = theme::find_theme(&value, st.config.dir(), &st.home).ok_or_else(|| format!("tema no encontrado: {value}"))?;
    theme::load_theme(&path)
}

pub fn theme_list(st: &HostState) -> Result<Vec<String>, String> {
    let mut themes = theme::installed_themes(&st.home);
    if let Ok(entries) = std::fs::read_dir(st.config.dir().join("themes")) {
        themes.extend(
            entries
                .flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_owned))
                .filter(|n| n.ends_with(".json")),
        );
    }
    Ok(themes)
}

pub fn config_set_key(st: &HostState, name: String, key: String, value: Value) -> Result<(), String> {
    st.config.set_key(&name, &key, value)
}

pub fn file_read(st: &HostState, path: String, host: Option<String>) -> Result<TextFile, ReadError> {
    match st.workspaces.run(host, move |w| w.file_read(path)) {
        Ok(read) => read.map_err(ReadError::from),
        Err(message) => Err(ReadError::Io { message }),
    }
}

pub fn file_write(st: &HostState, path: String, text: String, expected: Option<Version>, force: bool, host: Option<String>) -> Result<WriteOutcome, String> {
    st.workspaces.run(host, move |w| w.file_write(path, text, expected, force)).map(WriteOutcome::from)
}

/// `None` when the file is gone or the host cannot be reached.
pub fn file_version(st: &HostState, path: String, host: Option<String>) -> Result<Option<Version>, String> {
    Ok(st.workspaces.run(host, move |w| w.file_version(path)).ok().flatten())
}

pub fn file_watch(st: &HostState, paths: Vec<String>, host: Option<String>) -> Result<(), String> {
    match remote_host(host.as_deref()) {
        None => {
            st.open_files.set(&st.client, capy_core::fs::parent_dirs(&paths));
        }
        Some(h) => {
            let _ = st.workspaces.send(h, RpcRequest::FileWatch { paths });
        }
    }
    Ok(())
}

/// Raw bytes for viewers (images, PDF): the transport sends them as a binary response.
pub fn file_bytes(st: &HostState, path: String, host: Option<String>) -> Result<Vec<u8>, String> {
    st.workspaces.run(host, move |w| w.file_bytes(path))
}

pub fn backup_write(st: &HostState, key: String, json: String, turn: Option<Turn>) -> Result<(), String> {
    st.backups.write(&key, &json, turn)
}

pub fn backup_read(st: &HostState, key: String) -> Result<Option<String>, String> {
    st.backups.read(&key)
}

pub fn backup_delete(st: &HostState, key: String, turn: Option<Turn>) -> Result<(), String> {
    st.backups.delete(&key, turn)
}

pub fn backup_keys(st: &HostState) -> Result<Vec<String>, String> {
    Ok(st.backups.keys())
}

pub fn index_search(st: &HostState, root: String, query: String, host: Option<String>) -> Result<IndexResults, String> {
    st.workspaces.run(host, move |w| w.index_search(root, query))
}

pub fn index_invalidate(st: &HostState, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.index_invalidate())
}

pub fn agent_files(st: &HostState, root: String, host: Option<String>) -> Result<Vec<AgentFile>, String> {
    st.workspaces.run(host, move |w| w.agent_files(root))
}
