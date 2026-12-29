use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path};

use super::{
    arguments, extract_from_fd_paths, looks_like_uuid, min_mtime, mtime_unix, read_capped, resolve, same_path, AgentProcess,
    Conversation, Lookup, Source, MAX_FOLDER_ENTRIES, MAX_MAP_BYTES,
};

pub(crate) fn find(process: &AgentProcess) -> Option<Conversation> {
    let root = process.home.join(".gemini/antigravity-cli");
    resolve(&[
        &|| arguments("agy", process),
        &|| extract_from_fd_paths("agy", &root, &process.open_files),
        &|| disk(&root, process),
    ])
}

pub(crate) fn id_from_open_file(config: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(config.join("brain")).ok()?;
    match relative.components().next()? {
        Component::Normal(segment) => segment.to_str().and_then(looks_like_uuid),
        _ => None,
    }
}

fn disk(root: &Path, process: &AgentProcess) -> Lookup {
    let Some(cwd) = process.cwd.as_deref() else {
        return Lookup::Missing;
    };
    let Some(bytes) = read_capped(&root.join("cache/last_conversations.json"), MAX_MAP_BYTES) else {
        return Lookup::Missing;
    };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return Lookup::Missing;
    };
    let mut ids = BTreeSet::new();
    for (folder, value) in map {
        if !same_path(Path::new(folder.as_str()), cwd) {
            continue;
        }
        let Some(id) = value.as_str().and_then(looks_like_uuid) else {
            continue;
        };
        ids.insert(id);
        if ids.len() > 1 {
            return Lookup::Ambiguous;
        }
    }
    let Some(id) = ids.into_iter().next() else {
        return Lookup::Missing;
    };
    if !changed_since(&root.join("brain").join(&id), process.since_unix) {
        return Lookup::Missing;
    }
    Lookup::Found(Conversation { id, source: Source::Disk })
}

fn changed_since(dir: &Path, since_unix: u64) -> bool {
    let min = min_mtime(since_unix);
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return false;
    };
    if !meta.file_type().is_dir() {
        return false;
    }
    if mtime_unix(&meta).is_some_and(|modified| modified >= min) {
        return true;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().take(MAX_FOLDER_ENTRIES).any(|entry| {
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            return false;
        };
        (meta.file_type().is_file() || meta.file_type().is_dir())
            && mtime_unix(&meta).is_some_and(|modified| modified >= min)
    })
}
