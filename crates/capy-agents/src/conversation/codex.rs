use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::{
    agent_config_root, arguments, extract_from_fd_paths, extract_trailing_uuid, json_lines, looks_like_uuid, recent_records,
    resolve, same_path, AgentProcess, Conversation, Lookup, Source, MAX_FIRST_LINE_BYTES, MAX_FOLDER_ENTRIES,
};

pub(crate) fn find(process: &AgentProcess) -> Option<Conversation> {
    let Some(config) = agent_config_root("codex", process) else {
        return resolve(&[&|| arguments("codex", process)]);
    };
    resolve(&[
        &|| extract_from_fd_paths("codex", &config, &process.open_files),
        &|| arguments("codex", process),
        &|| disk(&config, process),
    ])
}

pub(crate) fn id_from_open_file(config: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(config.join("sessions")).ok()?;
    if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
        return None;
    }
    path.file_stem().and_then(|s| s.to_str()).and_then(extract_trailing_uuid)
}

/// Subfolders by name, newest date first.
fn dated_folders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .take(MAX_FOLDER_ENTRIES)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    folders.sort_unstable_by(|a, b| b.cmp(a));
    folders
}

/// The two newest days, so a conversation started before midnight is found too.
fn day_folders(root: &Path) -> Vec<PathBuf> {
    dated_folders(root)
        .iter()
        .flat_map(|year| dated_folders(year))
        .flat_map(|month| dated_folders(&month))
        .take(2)
        .collect()
}

fn disk_id(path: &Path, cwd: &Path) -> Option<String> {
    let first = json_lines(path, MAX_FIRST_LINE_BYTES).next()?;
    if first.get("type")?.as_str()? != "session_meta" {
        return None;
    }
    let payload = first.get("payload")?;
    if !same_path(Path::new(payload.get("cwd")?.as_str()?), cwd) {
        return None;
    }
    looks_like_uuid(payload.get("id")?.as_str()?)
}

fn disk(config: &Path, process: &AgentProcess) -> Lookup {
    let Some(cwd) = process.cwd.as_deref() else {
        return Lookup::Missing;
    };
    let mut ids = BTreeSet::new();
    for day in day_folders(&config.join("sessions")) {
        let Some(records) = recent_records(&day, process.since_unix) else {
            return Lookup::Ambiguous;
        };
        ids.extend(records.iter().filter_map(|path| disk_id(path, cwd)));
    }
    Lookup::from_ids(ids, Source::Disk)
}
