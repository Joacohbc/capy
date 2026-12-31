//! App-wide state the UI keeps on this machine (window state, config files) and the layout of
//! each Space on its host (D41).

use capy_core::space_memory::{self, Memory, Space, Texts};
use capy_core::space_state::{SaveOutcome, StoredSpace};
use serde_json::Value;

use crate::state::HostState;

/// Version, `home` and what the transport knows about its display; filled in by the transport.
pub fn app_info(st: &HostState) -> Result<Value, String> {
    Ok(st.info.clone())
}

pub fn state_load(st: &HostState, name: String) -> Result<Option<String>, String> {
    st.state.load(&name).map_err(|e| e.to_string())
}

pub fn state_save(st: &HostState, name: String, json: String) -> Result<(), String> {
    st.state.save(&name, &json).map_err(|e| e.to_string())
}

pub fn config_read(st: &HostState, name: String) -> Result<Option<String>, String> {
    st.config.read(&name)
}

pub fn config_dir_path(st: &HostState) -> Result<String, String> {
    Ok(st.config.dir().to_string_lossy().into_owned())
}

pub fn space_state_list(st: &HostState, host: Option<String>) -> Result<Vec<StoredSpace>, String> {
    st.workspaces.run(host, move |w| w.space_state_list())
}

pub fn space_state_load(st: &HostState, id: String, host: Option<String>) -> Result<Option<StoredSpace>, String> {
    st.workspaces.run(host, move |w| w.space_state_load(id))
}

pub fn space_state_save(st: &HostState, id: String, base_rev: u64, json: String, host: Option<String>) -> Result<SaveOutcome, String> {
    st.workspaces.run(host, move |w| w.space_state_save(id, base_rev, json))
}

pub fn space_state_delete(st: &HostState, id: String, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.space_state_delete(id))
}

/// `README.md` of the memory the agents of a Space of this machine share (D70), created if missing.
pub fn space_memory_open(_st: &HostState, space: Space, texts: Texts) -> Result<String, String> {
    let opened = Memory::new(&space_memory::root(), space, texts).and_then(|memory| memory.open());
    let path = opened.map_err(|e| match e.as_str() {
        space_memory::NO_GIT => "git no está instalado, y la memoria del espacio lo necesita".into(),
        e if e.starts_with(space_memory::BUSY) => "hay una operación de git a medias en la memoria del espacio: termínala antes de abrirla".into(),
        e if e.starts_with(space_memory::OLD_COMMIT) => "la memoria del espacio tiene un commit antiguo abierto: vuelve a una rama antes de abrirla".into(),
        e => format!("no se pudo abrir la memoria del espacio: {e}"),
    })?;
    Ok(path.to_string_lossy().into_owned())
}
