//! Streaming workspace search: a background thread here, or the SSH host's worker. Starting a
//! search cancels the previous one; results go to the caller's channel, tagged with `id`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use capy_core::search::{self, Options};
use serde_json::json;

use crate::state::{lock, remote_host, HostState};
use crate::Channel;

pub fn search_start(st: &HostState, id: u64, root: String, query: String, options: Options, host: Option<String>, events: Channel) -> Result<(), String> {
    if let Some(h) = remote_host(host.as_deref()) {
        if let Err(message) = st.workspaces.start_search(h, id, root, query, options, events.clone()) {
            let _ = events.send(json!({ "kind": "error", "id": id, "message": message }));
        }
        return Ok(());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut running = lock(&st.searches);
        for flag in running.values() {
            flag.store(true, Ordering::Relaxed);
        }
        running.clear();
        running.insert(id, cancel.clone());
    }
    std::thread::spawn(move || {
        let result = search::search(&PathBuf::from(root), &query, &options, &cancel, |file| {
            let _ = events.send(json!({ "kind": "file", "id": id, "file": file }));
        });
        let _ = match result {
            Ok(summary) => events.send(json!({ "kind": "done", "id": id, "summary": summary })),
            Err(message) => events.send(json!({ "kind": "error", "id": id, "message": message })),
        };
    });
    Ok(())
}

pub fn search_cancel(st: &HostState, host: Option<String>) -> Result<(), String> {
    if let Some(h) = remote_host(host.as_deref()) {
        st.workspaces.cancel_search(h);
        return Ok(());
    }
    let mut running = lock(&st.searches);
    for flag in running.values() {
        flag.store(true, Ordering::Relaxed);
    }
    running.clear();
    Ok(())
}
