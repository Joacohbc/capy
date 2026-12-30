//! Host side of the `.capynote` archive (.docs/notes.md): filesystem staging, atomic writes,
//! free space/inodes/memory checks and remote cache. The zip format, limits, compatibility rules
//! and structural estimates live in `carpinote-core`.

use carpinote_core::{PackAsset, PackInput};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub use carpinote_core::{
    asset_limit, check_version, estimated_doc_memory, estimated_draft_memory, estimated_json_memory, estimated_open_memory, extension, is_archive_asset_name, is_plain_name, media_limit,
    merged_meta, scan_json_bytes, threshold_warnings, version_of, Inspection, JsonHeader, JsonStats, LargestAsset, ThresholdFile, ThresholdSnapshot, ThresholdWarning,
    AUDIO_EXTS, BR_COST, DOM_NODE_COST, FORMAT_VERSION, IMAGE_EXTS, JSON_BYTE_COST, JSON_VALUE_COST, MAX_ARCHIVE_BYTES, MAX_ASSETS, MAX_ASSET_BYTES, MAX_AUDIO_BYTES,
    MAX_COMPRESSION_RATIO, MAX_DOC_VERSION, MAX_IMAGE_BYTES, MAX_UNCOMPRESSED_BYTES, VIDEO_EXTS,
};

pub const SOURCE_VERSION_FILE: &str = "source-version";

const MIB: u64 = 1024 * 1024;

/// Maps a note asset name capy accepts (for example `aux.png` or `a:b.png`) to a component that
/// is safe as a plain file name on every platform. Mirrors `safeStagedComponent` in carpinote's
/// editor so archive assets keep the same identity on both sides.
pub fn safe_staged_component(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let trimmed = cleaned.trim_end_matches(['.', ' ']);
    if trimmed.is_empty() { "asset".into() } else { trimmed.into() }
}

/// Immutable staging name for an archive asset opened at `entry_index`.
pub fn archive_staged_name(entry_index: usize, name: &str) -> String {
    format!("load-{entry_index}-{}", safe_staged_component(name))
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub archive_path: String,
    pub asset_name: String,
    pub staged_name: String,
    pub size_bytes: u64,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    pub title: String,
    pub doc_json: Option<String>,
    pub markdown: String,
    pub meta: String,
    pub assets: Vec<Asset>,
    pub source_version: u64,
    pub has_history: bool,
}

impl Default for Contents {
    fn default() -> Self {
        Self {
            title: String::new(),
            doc_json: None,
            markdown: String::new(),
            meta: "{}".into(),
            assets: Vec::new(),
            source_version: FORMAT_VERSION,
            has_history: false,
        }
    }
}

fn empty_meta_json() -> String {
    "{}".into()
}

/// What gets written: the serialized document plus staged files and their names in `assets/`.
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Payload {
    pub markdown: String,
    pub doc_json: String,
    #[serde(default = "empty_meta_json")]
    pub meta: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub assets: Vec<PayloadAsset>,
    /// Marks of the checkpoint, such as the attachment it belongs to.
    #[serde(default)]
    pub trailers: Vec<carpinote_history::Trailer>,
}

impl Default for Payload {
    fn default() -> Self {
        Self { markdown: String::new(), doc_json: String::new(), meta: empty_meta_json(), title: String::new(), assets: Vec::new(), trailers: Vec::new() }
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PayloadAsset {
    pub staged_name: String,
    pub export_name: String,
}

fn existing_ancestor(path: &Path) -> &Path {
    let mut current = path;
    while !current.exists() {
        let Some(parent) = current.parent() else { return Path::new("/") };
        if parent == current {
            return current;
        }
        current = parent;
    }
    current
}

pub(crate) fn filesystem_space(path: &Path) -> Result<(u64, u64), String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let target = existing_ancestor(path);
    let c_path = CString::new(target.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
        return Err(format!("no se puede consultar el espacio libre: {}", std::io::Error::last_os_error()));
    }
    let block_size = if stat.f_frsize > 0 { stat.f_frsize as u64 } else { stat.f_bsize as u64 };
    let total = (stat.f_blocks as u64).saturating_mul(block_size);
    let available = (stat.f_bavail as u64).saturating_mul(block_size);
    Ok((total, available))
}

pub fn free_space_margin(_total: u64) -> u64 {
    512 * MIB
}

pub fn check_free_space_against(total: u64, available: u64, needed: u64) -> Result<(), String> {
    let margin = free_space_margin(total);
    let required = needed.saturating_add(margin);
    if available < required {
        return Err(format!(
            "no hay espacio libre suficiente: se necesitan {} MB y hay {} MB",
            required / MIB,
            available / MIB
        ));
    }
    Ok(())
}

pub fn ensure_free_space_with(path: &Path, needed: u64, space: impl FnOnce(&Path) -> Result<(u64, u64), String>) -> Result<(), String> {
    let (total, available) = space(path)?;
    check_free_space_against(total, available, needed)
}

pub fn free_inodes_margin(total: u64) -> u64 {
    (total / 100).max(10_000)
}

pub fn check_free_inodes_against(total: u64, available: u64, entries: u64) -> Result<(), String> {
    if total == 0 {
        return Ok(());
    }
    let required = entries.saturating_add(free_inodes_margin(total));
    if available < required {
        return Err(format!("no hay inodos libres suficientes: se necesitan {} y hay {}", required, available));
    }
    Ok(())
}

pub(crate) fn filesystem_inodes(path: &Path) -> Result<(u64, u64), String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let target = existing_ancestor(path);
    let c_path = CString::new(target.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
        return Err(format!("no se puede consultar el espacio libre: {}", std::io::Error::last_os_error()));
    }
    Ok((stat.f_files as u64, stat.f_favail as u64))
}

pub fn ensure_free_inodes_with(path: &Path, entries: u64, inodes: impl FnOnce(&Path) -> Result<(u64, u64), String>) -> Result<(), String> {
    let (total, available) = inodes(path)?;
    check_free_inodes_against(total, available, entries)
}

/// Refuses to write when the needed entries plus an inode safety margin do not fit on the device.
pub fn ensure_free_inodes(path: &Path, entries: u64) -> Result<(), String> {
    #[cfg(test)]
    {
        let _ = (path, entries);
        return Ok(());
    }
    #[cfg(not(test))]
    {
        ensure_free_inodes_with(path, entries, filesystem_inodes)
    }
}

#[cfg(any(test, feature = "test-hooks"))]
fn space_override() -> Option<(u64, u64)> {
    FREE_SPACE_OVERRIDE.with(|slot| slot.get())
}

#[cfg(not(any(test, feature = "test-hooks")))]
fn space_override() -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
pub(crate) fn space_stats(_path: &Path) -> Result<(u64, u64), String> {
    if let Some(space) = space_override() {
        return Ok(space);
    }
    Ok((u64::MAX, u64::MAX))
}

#[cfg(not(test))]
pub(crate) fn space_stats(path: &Path) -> Result<(u64, u64), String> {
    if let Some(space) = space_override() {
        return Ok(space);
    }
    filesystem_space(path)
}

#[cfg(test)]
pub(crate) fn inode_stats(_path: &Path) -> Result<(u64, u64), String> {
    Ok((u64::MAX, u64::MAX))
}

#[cfg(not(test))]
pub(crate) fn inode_stats(path: &Path) -> Result<(u64, u64), String> {
    filesystem_inodes(path)
}

fn megabytes_ceil(bytes: u64) -> u64 {
    bytes.saturating_add(MIB - 1) / MIB
}

fn memory_from_proc() -> Option<(u64, u64)> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let mut total_kb = None;
    let mut available_kb = None;
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else { continue };
        let Some(kb) = rest.split_whitespace().next().and_then(|value| value.parse::<u64>().ok()) else { continue };
        match key {
            "MemTotal" => total_kb = Some(kb),
            "MemAvailable" => available_kb = Some(kb),
            _ => {}
        }
    }
    Some((total_kb?.saturating_mul(1024), available_kb?.saturating_mul(1024)))
}

fn memory_from_sysinfo() -> Result<(u64, u64), String> {
    let mut info: libc::sysinfo = unsafe { std::mem::zeroed() };
    if unsafe { libc::sysinfo(&mut info) } != 0 {
        return Err(format!("no se puede consultar la memoria libre: {}", std::io::Error::last_os_error()));
    }
    let unit = info.mem_unit as u64;
    let total = (info.totalram as u64).saturating_mul(unit);
    let free = (info.freeram as u64).saturating_mul(unit);
    Ok((total, free))
}

fn system_memory() -> Result<(u64, u64), String> {
    memory_from_proc().map(Ok).unwrap_or_else(memory_from_sysinfo)
}

pub fn free_memory_margin(total: u64) -> u64 {
    (total / 10).max(512 * MIB)
}

pub fn check_free_memory_against(total: u64, available: u64, needed: u64) -> Result<(), String> {
    let margin = free_memory_margin(total);
    let required = needed.saturating_add(margin);
    if available < required {
        return Err(format!(
            "la nota necesita unos {} MB de memoria para abrirse y solo hay {} MB libres",
            megabytes_ceil(needed),
            available / MIB
        ));
    }
    Ok(())
}

pub fn ensure_free_memory_with(needed: u64, memory: impl FnOnce() -> Result<(u64, u64), String>) -> Result<(), String> {
    let (total, available) = memory()?;
    check_free_memory_against(total, available, needed)
}

#[cfg(test)]
pub(crate) fn default_open_memory() -> Result<(u64, u64), String> {
    Ok((u64::MAX, u64::MAX))
}

#[cfg(not(test))]
pub(crate) fn default_open_memory() -> Result<(u64, u64), String> {
    system_memory()
}

/// Refuses to open when the needed bytes plus a RAM safety margin do not fit in memory.
pub fn ensure_free_memory(needed: u64) -> Result<(), String> {
    ensure_free_memory_with(needed, default_open_memory)
}

#[cfg(any(test, feature = "test-hooks"))]
thread_local! {
    static FREE_SPACE_OVERRIDE: std::cell::Cell<Option<(u64, u64)>> = const { std::cell::Cell::new(None) };
}

#[cfg(any(test, feature = "test-hooks"))]
pub fn set_test_free_space_override(space: Option<(u64, u64)>) {
    FREE_SPACE_OVERRIDE.with(|slot| slot.set(space));
}

/// Refuses to write when the needed bytes plus a safety margin do not fit on the device.
pub fn ensure_free_space(path: &Path, needed: u64) -> Result<(), String> {
    #[cfg(any(test, feature = "test-hooks"))]
    if let Some(space) = FREE_SPACE_OVERRIDE.with(|slot| slot.get()) {
        return ensure_free_space_with(path, needed, |_| Ok(space));
    }
    #[cfg(test)]
    {
        let _ = (path, needed);
        return Ok(());
    }
    #[cfg(not(test))]
    {
        ensure_free_space_with(path, needed, filesystem_space)
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Payload version this crate understands (same rule as `carpinote-core`).
pub fn payload_version(payload: &Payload) -> u64 {
    carpinote_core::payload_version(&payload.doc_json, &payload.meta)
}

fn has_excessive_nesting(text: &str, name: &str) -> bool {
    let mut reader = Cursor::new(text.as_bytes());
    matches!(carpinote_core::scan_json_stream(&mut reader, text.len() as u64, name), Err(error) if error.contains("demasiado anidado"))
}

/// Refuses to rewrite a note saved by a newer editor or with excessively nested JSON.
pub fn ensure_writable(payload: &Payload) -> Result<(), String> {
    if has_excessive_nesting(&payload.doc_json, "doc.json") {
        return Err("doc.json demasiado anidado".into());
    }
    if has_excessive_nesting(&payload.meta, "meta.json") {
        return Err("meta.json demasiado anidado".into());
    }
    check_version(payload_version(payload))
}

pub fn write_source_version(stage: &Path, version: u64) -> Result<(), String> {
    fs::write(stage.join(SOURCE_VERSION_FILE), version.to_string()).map_err(|e| e.to_string())
}

pub fn read_source_version(stage: &Path) -> u64 {
    match fs::read_to_string(stage.join(SOURCE_VERSION_FILE)) {
        Ok(text) => text.trim().parse::<u64>().unwrap_or(MAX_DOC_VERSION + 1),
        Err(_) => FORMAT_VERSION,
    }
}

pub fn ensure_source_writable(stage: &Path) -> Result<(), String> {
    check_version(read_source_version(stage))
}

/// Source version of an archive on disk, read without unpacking its assets. Unreadable means future.
pub fn source_version(archive: &Path) -> u64 {
    source_version_with_memory(archive, default_open_memory)
}

pub(crate) fn source_version_with_memory(
    archive: &Path,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> u64 {
    let Ok(meta) = fs::metadata(archive) else { return MAX_DOC_VERSION + 1 };
    if meta.len() == 0 {
        return FORMAT_VERSION;
    }
    // Refuse to materialize an archive that cannot fit in memory before reading it; the caller
    // treats the note as future (read-only) instead of aborting the process.
    if ensure_free_memory_with(meta.len(), memory).is_err() {
        return MAX_DOC_VERSION + 1;
    }
    let Ok(bytes) = fs::read(archive) else { return MAX_DOC_VERSION + 1 };
    carpinote_core::source_version(&bytes)
}

/// Reads a whole local file after checking its size against an optional cap and the free-memory
/// budget (including the safety margin). Hosts use this for notes and picked media instead of the
/// generic viewer byte command, whose limits are unrelated to notes.
pub fn read_file_checked(path: &Path, max_bytes: Option<u64>) -> Result<Vec<u8>, String> {
    read_file_checked_with_memory(path, max_bytes, default_open_memory)
}

pub(crate) fn read_file_checked_with_memory(
    path: &Path,
    max_bytes: Option<u64>,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<Vec<u8>, String> {
    let meta = fs::metadata(path).map_err(|e| format!("no se puede leer el archivo: {e}"))?;
    if !meta.is_file() {
        return Err("no es un archivo regular".into());
    }
    if let Some(max) = max_bytes {
        if meta.len() > max {
            return Err(format!("archivo demasiado grande ({} MB)", meta.len() / MIB));
        }
    }
    let (total, available) = memory()?;
    check_free_memory_against(total, available, meta.len())?;
    fs::read(path).map_err(|e| format!("no se puede leer el archivo: {e}"))
}

pub fn source_version_from_bytes(bytes: &[u8]) -> u64 {
    carpinote_core::source_version(bytes)
}

fn conservative_json_stats(raw_bytes: u64) -> JsonStats {
    JsonStats { raw_bytes, values: raw_bytes, ..Default::default() }
}

fn scan_regular_json_file(path: &Path, name: &str) -> Result<JsonStats, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.file_type().is_file() {
        return Err(format!("{} no es un archivo regular", path.display()));
    }
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(format!("{} no es un archivo regular", path.display()));
    }
    carpinote_core::scan_json_stream(&mut file, meta.len(), name)
}

pub fn draft_memory_needed(path: &Path) -> Result<u64, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.file_type().is_file() {
        return Err("el borrador no es un archivo regular".into());
    }
    let len = meta.len();
    let stats = scan_regular_json_file(path, "draft.json").unwrap_or_else(|_| conservative_json_stats(len));
    Ok(estimated_draft_memory(&stats))
}

/// Refuses to load a draft whose structural memory estimate does not fit in RAM.
pub fn ensure_draft_memory(path: &Path) -> Result<(), String> {
    ensure_free_memory_with(draft_memory_needed(path)?, default_open_memory)
}

/// Reads the zip central directory plus a streamed scan of doc.json (never materializing it) to
/// report sizes and warning thresholds before extracting.
pub fn inspect(archive: &Path) -> Result<Inspection, String> {
    inspect_with_memory_reader(archive, system_memory)
}

pub(crate) fn inspect_with_memory_reader(
    archive: &Path,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<Inspection, String> {
    let meta = fs::metadata(archive).map_err(|e| format!("no se puede leer la nota: {e}"))?;
    if meta.len() == 0 {
        return Ok(Inspection::default());
    }
    // Check the archive size against the memory budget before reading it into a Vec.
    let (total, available) = memory()?;
    check_free_memory_against(total, available, meta.len())?;
    let bytes = fs::read(archive).map_err(|e| format!("no se puede leer la nota: {e}"))?;
    carpinote_core::inspect_with_memory(&bytes, || Ok((total, available)))
}

#[cfg(test)]
pub(crate) fn inspect_bytes_with_memory(bytes: &[u8], memory: impl FnOnce() -> Result<(u64, u64), String>) -> Result<Inspection, String> {
    carpinote_core::inspect_with_memory(bytes, memory)
}

pub fn inspect_bytes(bytes: &[u8]) -> Result<Inspection, String> {
    ensure_free_memory(bytes.len() as u64)?;
    carpinote_core::inspect_with_memory(bytes, system_memory)
}

struct CountingReader<'a, R: Read> {
    inner: &'a mut R,
    declared: u64,
    read: u64,
    name: &'a str,
}

impl<R: Read> Read for CountingReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.read = self.read.saturating_add(read as u64);
        if self.read > self.declared {
            return Err(std::io::Error::other(format!(
                "la entrada {} produce más bytes que el tamaño declarado en el zip",
                self.name
            )));
        }
        Ok(read)
    }
}

fn stream_error(name: &str, error: std::io::Error) -> String {
    let message = error.to_string();
    if message.contains("declarado") {
        return message;
    }
    format!("la entrada {name} no coincide con el tamaño declarado en el zip ({message})")
}

fn stream_zip_entry(bytes: &[u8], index: usize, dest: &Path, name: &str) -> Result<u64, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("la nota no es un zip válido: {e}"))?;
    let mut entry = zip.by_index(index).map_err(|e| e.to_string())?;
    let declared = entry.size();
    let mut reader = CountingReader { inner: &mut entry, declared, read: 0, name };
    let result = (|| -> Result<u64, String> {
        let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
        let copied = std::io::copy(&mut reader, &mut file).map_err(|error| stream_error(name, error))?;
        file.flush().map_err(|e| e.to_string())?;
        drop(file);
        fs::set_permissions(dest, fs::Permissions::from_mode(0o644)).map_err(|e| e.to_string())?;
        Ok(copied)
    })();
    if result.is_err() {
        let _ = fs::remove_file(dest);
    }
    result
}

fn declared_assets_bytes(bytes: &[u8]) -> Result<u64, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("la nota no es un zip válido: {e}"))?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|e| e.to_string())?;
        if !entry.is_dir() && entry.name().starts_with("assets/") {
            total = total.saturating_add(entry.size());
        }
    }
    Ok(total)
}

/// Extracts `archive` into `stage`: assets to `stage/assets/load-<index>-<safe-name>`, the history
/// to `stage/history.bundle`. Rejects unsafe paths, lying headers and insufficient resources.
pub fn unpack(archive: &Path, stage: &Path) -> Result<Contents, String> {
    unpack_with_memory(archive, stage, default_open_memory)
}

pub(crate) fn unpack_with_memory(
    archive: &Path,
    stage: &Path,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<Contents, String> {
    let meta = fs::metadata(archive).map_err(|e| format!("no se puede leer la nota: {e}"))?;
    if meta.len() == 0 {
        fs::create_dir_all(stage.join("assets")).map_err(|e| e.to_string())?;
        return Ok(Contents::default());
    }
    // Check metadata.len() against the memory budget before reading the whole archive.
    let (memory_total, memory_available) = memory()?;
    check_free_memory_against(memory_total, memory_available, meta.len())?;
    let bytes = fs::read(archive).map_err(|e| format!("no se puede leer la nota: {e}"))?;
    unpack_bytes_with_budget(&bytes, stage, memory_total, memory_available)
}

/// Extracts an archive already read into memory, streaming every asset to its staged file with a
/// counting reader instead of inflating it into a Vec.
pub fn unpack_bytes(bytes: &[u8], stage: &Path) -> Result<Contents, String> {
    unpack_bytes_with_memory(bytes, stage, default_open_memory)
}

pub(crate) fn unpack_bytes_with_memory(
    bytes: &[u8],
    stage: &Path,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<Contents, String> {
    let (memory_total, memory_available) = memory()?;
    check_free_memory_against(memory_total, memory_available, bytes.len() as u64)?;
    unpack_bytes_with_budget(bytes, stage, memory_total, memory_available)
}

fn unpack_bytes_with_budget(
    bytes: &[u8],
    stage: &Path,
    memory_total: u64,
    memory_available: u64,
) -> Result<Contents, String> {
    let assets_dir = stage.join("assets");
    if bytes.is_empty() {
        fs::create_dir_all(&assets_dir).map_err(|e| e.to_string())?;
        return Ok(Contents::default());
    }
    let needed_space = carpinote_core::needed_bytes_to_open(bytes)?;
    let declared_assets = declared_assets_bytes(bytes)?;
    let needed_memory = carpinote_core::needed_memory_to_open(bytes)?
        .saturating_add(bytes.len() as u64)
        .saturating_add(declared_assets);
    check_free_memory_against(memory_total, memory_available, needed_memory)?;
    let opened = carpinote_core::open(bytes)?;
    let history_bytes = opened.history_bundle.as_ref().map(|bundle| bundle.size_bytes).unwrap_or(0);
    if history_bytes > 0 {
        check_free_memory_against(memory_total, memory_available, needed_memory.saturating_add(history_bytes))?;
    }
    ensure_free_space(stage, needed_space)?;
    ensure_free_inodes(stage, (opened.assets.len() + 4) as u64)?;
    fs::create_dir_all(&assets_dir).map_err(|e| e.to_string())?;

    let mut contents = Contents {
        title: opened.title,
        doc_json: opened.doc_json,
        markdown: opened.markdown,
        meta: opened.meta,
        assets: Vec::with_capacity(opened.assets.len()),
        source_version: opened.source_version,
        has_history: opened.has_history,
    };
    for asset in opened.assets {
        let staged_name = archive_staged_name(asset.entry_index, &asset.asset_name);
        let size_bytes = stream_zip_entry(bytes, asset.entry_index, &assets_dir.join(&staged_name), &asset.asset_name)?;
        contents.assets.push(Asset { archive_path: asset.archive_path, asset_name: asset.asset_name, staged_name, size_bytes });
    }
    if let Some(bundle) = opened.history_bundle {
        let name = "history.bundle";
        stream_zip_entry(bytes, bundle.entry_index, &stage.join(name), name)?;
    }
    Ok(contents)
}

fn import_file(dest: &Path, bytes: &[u8]) -> Result<u64, String> {
    let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    fs::set_permissions(dest, fs::Permissions::from_mode(0o644)).map_err(|e| e.to_string())?;
    Ok(bytes.len() as u64)
}

pub(crate) fn write_0644(path: &Path, bytes: &[u8]) -> Result<u64, String> {
    import_file(path, bytes)
}

/// Validates unsafe names and returns each asset once. Only identical staged/export duplicates are skipped;
/// the same staged file pointing to a different export name is an error.
pub(crate) fn unique_payload_assets(payload: &Payload) -> Result<Vec<&PayloadAsset>, String> {
    let mut by_staged: HashMap<&str, &PayloadAsset> = HashMap::new();
    let mut exports = HashSet::new();
    let mut out = Vec::new();
    for asset in &payload.assets {
        if !is_plain_name(&asset.staged_name) || !is_plain_name(&asset.export_name) {
            return Err(format!("nombre de imagen inválido: {}", asset.export_name));
        }
        if let Some(previous) = by_staged.get(asset.staged_name.as_str()) {
            if previous.export_name == asset.export_name {
                continue;
            }
            return Err(format!("archivo repetido con distinto destino: {}", asset.staged_name));
        }
        if !exports.insert(asset.export_name.as_str()) {
            return Err(format!("nombre de destino repetido: {}", asset.export_name));
        }
        by_staged.insert(asset.staged_name.as_str(), asset);
        out.push(asset);
    }
    Ok(out)
}

pub(crate) fn staged_assets_bytes(stage: &Path, assets: &[&PayloadAsset]) -> u64 {
    let assets_dir = stage.join("assets");
    assets
        .iter()
        .filter_map(|asset| fs::metadata(assets_dir.join(&asset.staged_name)).ok())
        .fold(0u64, |total, meta| total.saturating_add(meta.len()))
}

fn pack_input(payload: &Payload, assets: Vec<PackAsset>, bundle: Option<Vec<u8>>, source_version: u64) -> PackInput {
    PackInput {
        markdown: payload.markdown.clone(),
        doc_json: payload.doc_json.clone(),
        meta: payload.meta.clone(),
        title: payload.title.clone(),
        assets,
        bundle,
        source_version,
    }
}

/// Writes the archive atomically (temp file + rename). Assets come from `stage/assets`.
pub fn pack(target: &Path, stage: &Path, payload: &Payload, bundle: Option<&Path>) -> Result<(), String> {
    pack_at(target, stage, payload, bundle, now_ms())
}

/// Same as [`pack`] with an explicit clock, for byte-stable golden tests.
pub fn pack_at(target: &Path, stage: &Path, payload: &Payload, bundle: Option<&Path>, clock_ms: u64) -> Result<(), String> {
    ensure_writable(payload)?;
    let assets = unique_payload_assets(payload)?;
    if target.exists() {
        check_version(source_version(target))?;
    }
    let parent = target.parent().ok_or("ruta inválida")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut needed = (payload.markdown.len() + payload.doc_json.len() + 1024) as u64;
    needed = needed.saturating_add(staged_assets_bytes(stage, &assets));
    let bundle = bundle.filter(|b| b.is_file());
    if let Some(bundle_path) = bundle {
        needed = needed.saturating_add(fs::metadata(bundle_path).map(|m| m.len()).unwrap_or(0));
    }
    ensure_free_space(parent, needed)?;

    let mut pack_assets = Vec::with_capacity(assets.len());
    for asset in &assets {
        match fs::read(stage.join("assets").join(&asset.staged_name)) {
            Ok(bytes) => pack_assets.push(PackAsset { export_name: asset.export_name.clone(), bytes }),
            Err(_) => continue,
        }
    }
    let bundle_bytes = match bundle {
        Some(path) => Some(fs::read(path).map_err(|e| e.to_string())?),
        None => None,
    };
    let source_version = payload_version(payload);
    let input = pack_input(payload, pack_assets, bundle_bytes, source_version);
    let bytes = carpinote_core::pack(input, clock_ms)?;

    let tmp = parent.join(format!(".{}.tmp.{}", target.file_name().and_then(|n| n.to_str()).unwrap_or("note"), std::process::id()));
    let result = (|| -> Result<(), String> {
        let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&tmp, target).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// The document of a new, empty note titled after its file name.
pub fn empty_payload(title: &str) -> Payload {
    let doc = json!({ "version": FORMAT_VERSION, "title": title, "blocks": [{ "id": "b-init-1", "type": "paragraph", "children": [] }] });
    Payload { markdown: String::new(), doc_json: serde_json::to_string_pretty(&doc).unwrap_or_default(), meta: "{}".into(), title: title.into(), ..Default::default() }
}

/// Creates an empty note at `target`; fails if something already exists there.
pub fn create(target: &Path, stage_root: &Path) -> Result<PathBuf, String> {
    if target.exists() {
        return Err(format!("ya existe: {}", target.display()));
    }
    let title = target.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled Note").to_string();
    let scratch = stage_root.join(format!("create-{}", std::process::id()));
    fs::create_dir_all(scratch.join("assets")).map_err(|e| e.to_string())?;
    let result = pack(target, &scratch, &empty_payload(&title), None);
    let _ = fs::remove_dir_all(&scratch);
    result.map(|_| target.to_path_buf())
}

/// Most notes `create_titled` leaves in a folder.
pub const MAX_TITLED: usize = 200;

/// Creates an empty note in `folder`, under a free name made from `title`.
pub fn create_titled(folder: &Path, stage_root: &Path, title: &str) -> Result<PathBuf, String> {
    let count = fs::read_dir(folder).map(|entries| entries.count()).unwrap_or(0);
    if count >= MAX_TITLED {
        return Err(format!("hay {count} notas en {}: borra las que no necesites", folder.display()));
    }
    let clean: String = title.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '-' }).take(60).collect();
    let name = clean.trim_matches([' ', '-']);
    let name = if name.is_empty() { "nota" } else { name };
    let target = (1..=MAX_TITLED + 1)
        .map(|n| folder.join(if n == 1 { format!("{name}.carpi") } else { format!("{name} {n}.carpi") }))
        .find(|path| !path.exists())
        .ok_or("no hay un nombre libre para la nota")?;
    create(&target, stage_root)
}
