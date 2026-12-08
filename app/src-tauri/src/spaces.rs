//! Tauri commands for the layout of a Space kept on the machine it runs on (D41).

use capy_core::space_state::{SaveOutcome, StoredSpace};
use tauri::State;

use crate::workspace::{on, Workspaces};

#[tauri::command]
pub async fn space_state_list(host: Option<String>, ws: State<'_, Workspaces>) -> Result<Vec<StoredSpace>, String> {
    on(&ws, host, move |w| w.space_state_list()).await
}

#[tauri::command]
pub async fn space_state_load(id: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<Option<StoredSpace>, String> {
    on(&ws, host, move |w| w.space_state_load(id)).await
}

#[tauri::command]
pub async fn space_state_save(id: String, base_rev: u64, json: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<SaveOutcome, String> {
    on(&ws, host, move |w| w.space_state_save(id, base_rev, json)).await
}

#[tauri::command]
pub async fn space_state_delete(id: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<(), String> {
    on(&ws, host, move |w| w.space_state_delete(id)).await
}
