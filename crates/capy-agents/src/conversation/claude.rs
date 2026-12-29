use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use super::{
    agent_config_root, arguments, claude_project_name, extract_from_fd_paths, json_lines, looks_like_uuid, read_json_file,
    recent_records, resolve, same_path, AgentProcess, Conversation, Lookup, Source, MAX_FIRST_LINE_BYTES, MAX_REGISTRY_BYTES,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionRecord {
    pid: u64,
    session_id: String,
    proc_start: Option<Value>,
}

pub(crate) fn find(process: &AgentProcess) -> Option<Conversation> {
    let Some(config) = agent_config_root("claude", process) else {
        return resolve(&[&|| arguments("claude", process)]);
    };
    resolve(&[
        &|| registry(&config, process),
        &|| arguments("claude", process),
        &|| extract_from_fd_paths("claude", &config, &process.open_files),
        &|| disk(&config, process),
    ])
}

fn registry(config: &Path, process: &AgentProcess) -> Lookup {
    let Some(start) = process.start_time.as_deref() else {
        return Lookup::Missing;
    };
    let path = config.join("sessions").join(format!("{}.json", process.pid));
    let Some(record) = read_json_file::<SessionRecord>(&path, MAX_REGISTRY_BYTES) else {
        return Lookup::Missing;
    };
    if record.pid != u64::from(process.pid) {
        return Lookup::Missing;
    }
    let start_matches = match record.proc_start.as_ref() {
        Some(Value::String(value)) => value == start,
        Some(Value::Number(value)) => value.to_string() == start,
        _ => false,
    };
    if !start_matches {
        return Lookup::Missing;
    }
    Lookup::from_option(looks_like_uuid(&record.session_id), Source::Registry)
}

pub(crate) fn id_from_open_file(config: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(config.join("projects")).ok()?;
    if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
        return None;
    }
    path.file_stem().and_then(|s| s.to_str()).and_then(looks_like_uuid)
}

fn disk(config: &Path, process: &AgentProcess) -> Lookup {
    let Some(cwd) = process.cwd.as_deref() else {
        return Lookup::Missing;
    };
    let dir = config.join("projects").join(claude_project_name(cwd));
    let Some(records) = recent_records(&dir, process.since_unix) else {
        return Lookup::Ambiguous;
    };
    let ids = records
        .iter()
        .filter(|path| !belongs_to_another_folder(path, cwd))
        .filter_map(|path| path.file_stem().and_then(|s| s.to_str()).and_then(looks_like_uuid))
        .collect();
    Lookup::from_ids(ids, Source::Disk)
}

/// `/a_b` and `/a b` share a project folder; the conversation says which one it started in.
fn belongs_to_another_folder(path: &Path, cwd: &Path) -> bool {
    json_lines(path, MAX_FIRST_LINE_BYTES)
        .find_map(|line| line.get("cwd").and_then(Value::as_str).map(|recorded| !same_path(Path::new(recorded), cwd)))
        .unwrap_or(false)
}
