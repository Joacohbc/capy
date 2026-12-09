//! Files a client hands to an agent (a pasted image, a dropped or attached file): written where
//! agents on that machine read prompts (`/tmp/capy-prompts`, private to the user) and answered
//! with the path the client types into the terminal. Each transport brings the bytes its own way.

use capy_core::paste::{upload_file_name, MAX_UPLOAD_BYTES};

use crate::state::HostState;

/// Writes `bytes` as `name` (sanitized) on `host` and returns its path.
pub fn stage_upload(st: &HostState, host: Option<String>, name: &str, bytes: Vec<u8>) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("el archivo está vacío".into());
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(format!("el archivo supera {} MB", MAX_UPLOAD_BYTES / (1024 * 1024)));
    }
    let name = upload_file_name(name);
    let len = bytes.len();
    let exported = st.workspaces.run(host, {
        let name = name.clone();
        move |w| w.export_prompt("upload".into(), String::new(), vec![(name, bytes)])
    })?;
    let path = format!("{}/assets/{name}", exported.dir);
    // export_prompt writes assets best-effort: never hand an agent a path that is not there.
    match std::fs::metadata(&path) {
        Ok(m) if m.len() == len as u64 => Ok(path),
        _ => Err("no se pudo guardar el archivo".into()),
    }
}
