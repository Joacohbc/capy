//! `.capynote` notes host layer (.docs/notes.md): filesystem staging, atomic writes, resource
//! checks and in-memory history over `carpinote-core` / `carpinote-history`. No Tauri dependency.

pub mod archive;
pub mod history;

use std::fs;
use std::path::{Path, PathBuf};

/// Validates a staging or draft token (`[A-Za-z0-9_-]`, at most 128 chars).
pub fn validate_token(token: &str) -> Result<(), String> {
    if token.is_empty() || token.len() > 128 || !token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("token de nota inválido".into());
    }
    Ok(())
}

/// The staging folder of one note panel (`root/<token>`); tokens are panel ids.
pub fn stage_dir(root: &Path, token: &str) -> Result<PathBuf, String> {
    validate_token(token)?;
    if token == "drafts" {
        return Err("token de nota inválido".into());
    }
    Ok(root.join(token))
}

/// Draft snapshot file for a document token (`root/drafts/<token>.json`).
pub fn draft_file(root: &Path, token: &str) -> Result<PathBuf, String> {
    validate_token(token)?;
    Ok(root.join("drafts").join(format!("{token}.json")))
}

/// Durable assets referenced by a draft (`root/drafts/<token>.assets/`).
pub fn draft_assets_dir(root: &Path, token: &str) -> Result<PathBuf, String> {
    validate_token(token)?;
    Ok(root.join("drafts").join(format!("{token}.assets")))
}

/// Removes staging folders whose panel no longer exists.
pub fn remove_orphans(root: &Path, live: &[String]) -> usize {
    let Ok(entries) = fs::read_dir(root) else { return 0 };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        // Drafts are keyed per document and live apart from the panel staging folders.
        if name == "drafts" {
            continue;
        }
        if !live.contains(&name) && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            history::forget(&entry.path().join("repo"));
            if fs::remove_dir_all(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests;
