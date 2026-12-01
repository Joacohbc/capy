//! Streaming workspace search: one background thread per search, cancellable by id.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use capy_core::search::{self, Options};
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::State;

#[derive(Default)]
pub struct Searches(Mutex<HashMap<u64, Arc<AtomicBool>>>);

#[tauri::command]
pub fn search_start(id: u64, root: String, query: String, options: Options, events: Channel<Value>, searches: State<Searches>) {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut running = searches.0.lock().unwrap_or_else(|e| e.into_inner());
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
}

#[tauri::command]
pub fn search_cancel(searches: State<Searches>) {
    let mut running = searches.0.lock().unwrap_or_else(|e| e.into_inner());
    for flag in running.values() {
        flag.store(true, Ordering::Relaxed);
    }
    running.clear();
}
