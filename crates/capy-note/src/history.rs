//! In-memory note history (.docs/notes.md): the git objects live in `carpinote-history` while a
//! panel is open; `history.bundle` travels inside the archive. The host only stages assets and
//! checks disk and memory budgets around the core operations.

use crate::archive::{self, Asset, Contents, JsonStats, Payload};
use carpinote_history::{CheckpointAsset, CheckpointFiles, Repository};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const MAX_COMMITS: usize = carpinote_history::MAX_COMMITS;

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    pub at: u64,
    pub message: String,
    pub trailers: Vec<carpinote_history::Trailer>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub current: Option<String>,
    pub undo: Option<String>,
    pub redo: Option<String>,
    pub total: usize,
    pub commits: Vec<Commit>,
}

enum CachedRepo {
    Loaded(Repository),
    /// A bundle failed to import (corrupt, unsafe shape or over budget); the original bundle is kept.
    Failed(String),
}

static REPOSITORIES: OnceLock<Mutex<HashMap<PathBuf, CachedRepo>>> = OnceLock::new();

fn repositories() -> &'static Mutex<HashMap<PathBuf, CachedRepo>> {
    REPOSITORIES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_repositories() -> MutexGuard<'static, HashMap<PathBuf, CachedRepo>> {
    repositories().lock().unwrap_or_else(|error| error.into_inner())
}

/// The history is native and in memory, so it is always available.
pub fn available() -> bool {
    true
}

fn sibling_bundle(repo: &Path) -> PathBuf {
    repo.parent().unwrap_or_else(|| Path::new(".")).join("history.bundle")
}

fn read_bundle_checked(
    bundle: &Path,
    meta: fs::Metadata,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<(Vec<u8>, u64), String> {
    if !meta.file_type().is_file() {
        return Err("historial inválido: el bundle no es un archivo regular".into());
    }
    let max = carpinote_history::MAX_HISTORY_UNCOMPRESSED_BYTES;
    if meta.len() > max {
        return Err(format!("el historial supera el tamaño máximo ({} MB)", max / (1024 * 1024)));
    }
    let (total, available) = memory()?;
    archive::check_free_memory_against(total, available, meta.len())?;
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(bundle)
        .map_err(|error| format!("no se puede leer el historial: {error}"))?;
    let opened = file.metadata().map_err(|error| format!("no se puede leer el historial: {error}"))?;
    if !opened.is_file() {
        return Err("historial inválido: el bundle no es un archivo regular".into());
    }
    let mut bytes = Vec::with_capacity(opened.len().min(max) as usize);
    let mut limited = (&mut file).take(max.saturating_add(1));
    limited.read_to_end(&mut bytes).map_err(|error| format!("no se puede leer el historial: {error}"))?;
    if bytes.len() as u64 > max {
        return Err(format!("el historial supera el tamaño máximo ({} MB)", max / (1024 * 1024)));
    }
    if bytes.len() as u64 > meta.len() {
        archive::check_free_memory_against(total, available, bytes.len() as u64)?;
    }
    let budget = available.saturating_sub(archive::free_memory_margin(total)).saturating_sub(bytes.len() as u64);
    Ok((bytes, budget))
}

fn load_bundle_bytes(bytes: &[u8], budget: u64) -> Result<Repository, String> {
    carpinote_history::import_bundle(bytes, budget)
}

pub(crate) fn load_sibling(repo: &Path) -> Result<Repository, String> {
    let bundle = sibling_bundle(repo);
    let meta = match fs::symlink_metadata(&bundle) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Repository::new()),
        Err(error) => return Err(format!("no se puede leer el historial: {error}")),
    };
    let (bytes, budget) = read_bundle_checked(&bundle, meta, archive::default_open_memory)?;
    load_bundle_bytes(&bytes, budget)
}

fn ensure_cached(repo: &Path) -> Result<(), String> {
    if let Some(entry) = lock_repositories().get(repo) {
        return match entry {
            CachedRepo::Loaded(_) => Ok(()),
            CachedRepo::Failed(error) => Err(error.clone()),
        };
    }
    let result = load_sibling(repo);
    let mut map = lock_repositories();
    match result {
        Ok(loaded) => {
            map.entry(repo.to_path_buf()).or_insert(CachedRepo::Loaded(loaded));
            Ok(())
        }
        Err(error) => {
            map.entry(repo.to_path_buf()).or_insert_with(|| CachedRepo::Failed(error.clone()));
            Err(error)
        }
    }
}

fn map_status(status: carpinote_history::Status) -> Status {
    Status {
        current: status.current,
        undo: status.undo,
        redo: status.redo,
        total: status.total,
        commits: status
            .commits
            .into_iter()
            .map(|commit| Commit { hash: commit.id, at: commit.time, message: commit.message, trailers: commit.trailers })
            .collect(),
    }
}

/// Drops the in-memory repository of a closing panel.
pub fn forget(repo: &Path) {
    lock_repositories().remove(repo);
}

/// Rebuilds the in-memory repository from a bundle. Missing or broken bundles leave no repository
/// cached and keep the original bundle untouched.
pub fn restore(repo: &Path, bundle: &Path) -> Result<(), String> {
    restore_with_memory(repo, bundle, archive::default_open_memory)
}

pub(crate) fn restore_with_memory(
    repo: &Path,
    bundle: &Path,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<(), String> {
    lock_repositories().remove(repo);
    let loaded = match fs::symlink_metadata(bundle) {
        Ok(meta) => read_bundle_checked(bundle, meta, memory).and_then(|(bytes, budget)| load_bundle_bytes(&bytes, budget)),
        Err(error) => Err(format!("no se puede leer el historial: {error}")),
    };
    match loaded {
        Ok(repo_state) => {
            lock_repositories().insert(repo.to_path_buf(), CachedRepo::Loaded(repo_state));
            Ok(())
        }
        Err(error) => {
            lock_repositories().insert(repo.to_path_buf(), CachedRepo::Failed(error.clone()));
            Err(error)
        }
    }
}

pub fn status(repo: &Path) -> Status {
    if ensure_cached(repo).is_err() {
        return Status::default();
    }
    let map = lock_repositories();
    match map.get(repo) {
        Some(CachedRepo::Loaded(loaded)) => map_status(carpinote_history::status(loaded)),
        Some(CachedRepo::Failed(_)) | None => Status::default(),
    }
}

/// Commits the document if it changed. Returns whether a checkpoint was made.
pub fn checkpoint(repo: &Path, stage: &Path, payload: &Payload, message: &str) -> Result<bool, String> {
    archive::ensure_source_writable(stage)?;
    archive::ensure_writable(payload)?;
    let payload_assets = archive::unique_payload_assets(payload)?;
    let mut files = CheckpointFiles {
        markdown: payload.markdown.clone(),
        doc_json: payload.doc_json.clone(),
        title: payload.title.clone(),
        assets: Vec::new(),
    };
    for asset in payload_assets {
        let Ok(bytes) = fs::read(stage.join("assets").join(&asset.staged_name)) else { continue };
        files.assets.push(CheckpointAsset { name: asset.export_name.clone(), bytes });
    }
    ensure_cached(repo)?;
    let mut map = lock_repositories();
    let CachedRepo::Loaded(loaded) = map.get_mut(repo).ok_or_else(|| "el historial no está disponible".to_string())? else {
        return Err("el historial no está disponible".to_string());
    };
    let made = carpinote_history::checkpoint_with_trailers(loaded, &files, message, &payload.trailers, archive::now_ms())?;
    Ok(made.is_some())
}

fn conservative_stats(raw_bytes: u64) -> JsonStats {
    JsonStats { raw_bytes, values: raw_bytes, ..Default::default() }
}

fn scan_or_conservative(text: &str, name: &str) -> JsonStats {
    carpinote_core::scan_json_bytes(text.as_bytes(), name).unwrap_or_else(|_| conservative_stats(text.len() as u64))
}

/// Moves `main` to `hash` (one of the tip's ancestors) and returns that checkpoint's document,
/// with its images copied into `stage/assets` under fresh names.
pub fn jump(repo: &Path, stage: &Path, hash: &str) -> Result<Contents, String> {
    jump_with_limits(repo, stage, hash, archive::space_stats, archive::inode_stats, archive::default_open_memory)
}

fn repository_memory(repo: &carpinote_history::Repository) -> u64 {
    repo.object_ids()
        .iter()
        .filter_map(|id| repo.object(id))
        .map(|(_, data)| 64u64.saturating_add(data.len() as u64))
        .fold(0u64, u64::saturating_add)
}

fn cached_repositories_memory(map: &HashMap<PathBuf, CachedRepo>) -> u64 {
    map.values()
        .filter_map(|entry| match entry {
            CachedRepo::Loaded(repo) => Some(repository_memory(repo)),
            CachedRepo::Failed(_) => None,
        })
        .fold(0u64, u64::saturating_add)
}

pub(crate) fn jump_with_limits(
    repo: &Path,
    stage: &Path,
    hash: &str,
    space: impl Fn(&Path) -> Result<(u64, u64), String>,
    inodes: impl Fn(&Path) -> Result<(u64, u64), String>,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<Contents, String> {
    ensure_cached(repo)?;
    let (memory_total, memory_available) = memory()?;
    // `jump` works on a cloned repository so `main` can stay untouched on failure; check that the
    // clone plus every cached repository fits before copying any object.
    let (mut candidate, cached_memory, clone_memory) = {
        let map = lock_repositories();
        let cached = cached_repositories_memory(&map);
        let loaded = match map.get(repo) {
            Some(CachedRepo::Loaded(loaded)) => loaded,
            Some(CachedRepo::Failed(error)) => return Err(error.clone()),
            None => return Err("el historial no tiene main".to_string()),
        };
        let clone_memory = repository_memory(loaded);
        archive::check_free_memory_against(memory_total, memory_available, cached.saturating_add(clone_memory))?;
        let cloned = loaded.clone();
        (cloned, cached, clone_memory)
    };
    let jumped = carpinote_history::jump(&mut candidate, hash)?;

    let doc_stats = match &jumped.doc_json {
        Some(text) if !text.is_empty() => scan_or_conservative(text, "doc.json"),
        _ => JsonStats::default(),
    };
    let meta_stats = if jumped.meta.is_empty() { JsonStats::default() } else { scan_or_conservative(&jumped.meta, "meta.json") };
    let asset_bytes = jumped.assets.iter().fold(0u64, |total, asset| total.saturating_add(asset.bytes.len() as u64));
    let needed_memory = cached_memory
        .saturating_add(clone_memory)
        .saturating_add(carpinote_core::estimated_open_memory(&doc_stats, &meta_stats, jumped.markdown.len() as u64))
        .saturating_add(asset_bytes);
    archive::check_free_memory_against(memory_total, memory_available, needed_memory)?;

    let entries = jumped.assets.len() as u64;
    let needed_space = asset_bytes.saturating_add(entries.saturating_mul(4096));
    let (stage_total, stage_available) = space(stage)?;
    archive::check_free_space_against(stage_total, stage_available, needed_space)?;
    let (inode_total, inode_available) = inodes(stage)?;
    archive::check_free_inodes_against(inode_total, inode_available, entries)?;

    let short = candidate.main.map(|oid| oid.to_hex().to_string()).unwrap_or_default().chars().take(7).collect::<String>();
    let stage_assets = stage.join("assets");
    fs::create_dir_all(&stage_assets).map_err(|error| error.to_string())?;
    let mut contents = Contents {
        title: jumped.title,
        doc_json: jumped.doc_json,
        markdown: jumped.markdown,
        meta: jumped.meta,
        assets: Vec::with_capacity(jumped.assets.len()),
        source_version: jumped.source_version,
        has_history: false,
    };
    let mut used = std::collections::HashSet::new();
    for asset in jumped.assets {
        let safe = archive::safe_staged_component(&asset.name);
        let mut staged_name = format!("hist-{short}-{safe}");
        let mut suffix = 1;
        while !used.insert(staged_name.clone()) {
            staged_name = format!("hist-{short}-{safe}-{suffix}");
            suffix += 1;
        }
        let dest = stage_assets.join(&staged_name);
        let size_bytes = archive::write_0644(&dest, &asset.bytes)?;
        contents.assets.push(Asset { archive_path: format!("assets/{}", asset.name), asset_name: asset.name, staged_name, size_bytes });
    }
    lock_repositories().insert(repo.to_path_buf(), CachedRepo::Loaded(candidate));
    Ok(contents)
}

/// Writes the current history into `out`; false when there is nothing to save.
pub fn export(repo: &Path, out: &Path) -> Result<bool, String> {
    ensure_cached(repo)?;
    let bundle = {
        let map = lock_repositories();
        match map.get(repo) {
            Some(CachedRepo::Loaded(loaded)) => carpinote_history::export_bundle(loaded)?,
            Some(CachedRepo::Failed(error)) => return Err(error.clone()),
            None => return Ok(false),
        }
    };
    let Some(bytes) = bundle else { return Ok(false) };
    let parent = out.parent().unwrap_or_else(|| Path::new("."));
    let tmp = parent.join(format!(".{}.tmp.{}", out.file_name().and_then(|name| name.to_str()).unwrap_or("history.bundle"), std::process::id()));
    let result = (|| -> Result<(), String> {
        let mut file = fs::File::create(&tmp).map_err(|error| error.to_string())?;
        use std::io::Write as _;
        file.write_all(&bytes).map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        drop(file);
        fs::rename(&tmp, out).map_err(|error| error.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map(|_| true)
}
