//! The `.capynote` zip (.docs/notes.md): `note.md`, `doc.json`, `meta.json`, `history.bundle` and
//! `assets/NN-name.ext`.

use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read, Seek, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const FORMAT_VERSION: u64 = 3;
/// Highest document version this crate understands (v4 media chips).
pub const MAX_DOC_VERSION: u64 = 4;
pub const MAX_ARCHIVE_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_UNCOMPRESSED_BYTES: u64 = 300 * 1024 * 1024;
pub const MAX_ASSETS: usize = 20;
pub const SOURCE_VERSION_FILE: &str = "source-version";
/// The biggest single asset (a video); images and audio have lower limits, see [`media_limit`].
pub const MAX_ASSET_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_AUDIO_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_COMPRESSION_RATIO: u64 = 100;

pub const IMAGE_EXTS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"];
/// Video and audio make a note format version 4 (.docs/notes.md).
pub const VIDEO_EXTS: [&str; 5] = ["mp4", "webm", "mov", "m4v", "ogv"];
pub const AUDIO_EXTS: [&str; 8] = ["mp3", "ogg", "oga", "opus", "wav", "m4a", "flac", "aac"];

const ALREADY_COMPRESSED: [&str; 18] = ["png", "jpg", "jpeg", "webp", "gif", "avif", "mp4", "webm", "mov", "m4v", "ogv", "ogg", "oga", "opus", "mp3", "m4a", "aac", "flac"];

/// Size limit for an asset by its extension, or `None` when it is not an accepted medium.
pub fn media_limit(name: &str) -> Option<u64> {
    let ext = extension(name);
    if IMAGE_EXTS.contains(&ext.as_str()) {
        Some(MAX_IMAGE_BYTES)
    } else if VIDEO_EXTS.contains(&ext.as_str()) {
        Some(MAX_ASSET_BYTES)
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        Some(MAX_AUDIO_BYTES)
    } else {
        None
    }
}

/// Per-file warning threshold: media gets its own limit; unknown/associated extensions get 50 MB.
pub fn asset_limit(name: &str) -> u64 {
    media_limit(name).unwrap_or(MAX_ASSET_BYTES)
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
#[derive(Deserialize, Debug)]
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
}

impl Default for Payload {
    fn default() -> Self {
        Self { markdown: String::new(), doc_json: String::new(), meta: empty_meta_json(), title: String::new(), assets: Vec::new() }
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PayloadAsset {
    pub staged_name: String,
    pub export_name: String,
}

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LargestAsset {
    pub name: String,
    pub bytes: u64,
}

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub entries: usize,
    pub compressed_bytes: u64,
    pub uncompressed_bytes: u64,
    pub largest: LargestAsset,
    pub ratio: f64,
    pub warnings: Vec<String>,
}

/// A bare file name: no separators, no `..`, not hidden.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains('/') && !name.contains('\\') && !name.contains('\0')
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

pub fn free_space_margin(total: u64) -> u64 {
    (total / 20).max(512 * 1024 * 1024)
}

pub fn check_free_space_against(total: u64, available: u64, needed: u64) -> Result<(), String> {
    let margin = free_space_margin(total);
    let required = needed.saturating_add(margin);
    if available < required {
        return Err(format!(
            "no hay espacio libre suficiente: se necesitan {} MB y hay {} MB",
            required / (1024 * 1024),
            available / (1024 * 1024)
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
        return Err(format!(
            "no hay inodos libres suficientes: se necesitan {} y hay {}",
            required, available
        ));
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

#[cfg(debug_assertions)]
fn space_override() -> Option<(u64, u64)> {
    FREE_SPACE_OVERRIDE.with(|slot| slot.get())
}

#[cfg(not(debug_assertions))]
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

const MIB: u64 = 1024 * 1024;

fn megabytes_ceil(bytes: u64) -> u64 {
    bytes.saturating_add(MIB - 1) / MIB
}

// Structural memory estimate for opening a note. The WebView is WebKitGTK/JavaScriptCore,
// not V8, and also renders DOM nodes. Measured with JSC (RSS bytes per raw byte):
// `[{"<distinct key>":0},...]` 30.8, `[[[]],...]` 28.5, `[[],...]` 24.3, `[{},...]` 24.0.
// JSON_BYTE_COST covers the Rust String, the IPC escaped copy (up to 2x) and the JS string: 8.
// JSON_VALUE_COST covers JSC parsing at about 31 bytes/raw byte with >=2 raw bytes per value
// (~62 bytes/value), plus hydrate's second model, rounded up by 1.5x: 96.
// DOM_NODE_COST covers one table cell, block or chip (td + caret slot + layout boxes), conservatively: 4096.
// BR_COST covers a newline inside a string becoming a <br>/line box in dom.js appendRuns: 512.
pub const JSON_BYTE_COST: u64 = 8;
pub const JSON_VALUE_COST: u64 = 96;
pub const DOM_NODE_COST: u64 = 4096;
pub const BR_COST: u64 = 512;
// note.md becomes a raw byte buffer, a Rust String, an IPC string and a JS string.
const MARKDOWN_OPEN_MEMORY_FACTOR: u64 = 4;

pub fn estimated_json_memory(stats: &JsonStats) -> u64 {
    stats
        .raw_bytes
        .saturating_mul(JSON_BYTE_COST)
        .saturating_add(stats.values.saturating_mul(JSON_VALUE_COST))
}

pub fn estimated_doc_memory(stats: &JsonStats, markdown_bytes: u64) -> u64 {
    estimated_json_memory(stats)
        .saturating_add(
            stats
                .blocks
                .saturating_add(stats.table_cells)
                .saturating_add(stats.chips)
                .saturating_mul(DOM_NODE_COST),
        )
        .saturating_add(stats.line_breaks.saturating_mul(BR_COST))
        .saturating_add(markdown_bytes.saturating_mul(MARKDOWN_OPEN_MEMORY_FACTOR))
}

pub fn estimated_draft_memory(stats: &JsonStats) -> u64 {
    estimated_json_memory(stats)
        .saturating_add(
            stats
                .blocks
                .saturating_add(stats.table_cells)
                .saturating_add(stats.chips)
                .saturating_mul(DOM_NODE_COST),
        )
        .saturating_add(stats.line_breaks.saturating_mul(BR_COST))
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

pub fn ensure_free_memory_with(needed: u64, memory: impl FnOnce() -> Result<(u64, u64), String>) -> Result<(), String> {
    let (total, available) = memory()?;
    let margin = (total / 10).max(512 * MIB);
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

#[cfg(debug_assertions)]
thread_local! {
    static FREE_SPACE_OVERRIDE: std::cell::Cell<Option<(u64, u64)>> = const { std::cell::Cell::new(None) };
}

#[cfg(debug_assertions)]
pub fn set_test_free_space_override(space: Option<(u64, u64)>) {
    FREE_SPACE_OVERRIDE.with(|slot| slot.set(space));
}

/// Refuses to write when the needed bytes plus a safety margin do not fit on the device.
pub fn ensure_free_space(path: &Path, needed: u64) -> Result<(), String> {
    #[cfg(debug_assertions)]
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

pub fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

fn put_indent(out: &mut Vec<u8>, depth: usize) {
    for _ in 0..depth {
        out.extend_from_slice(b"  ");
    }
}

fn copy_raw_string<R: Read>(reader: &mut ByteReader<R>, out: &mut Vec<u8>) -> Result<(), String> {
    out.push(b'"');
    loop {
        let Some(byte) = reader.next_byte()? else { return Err("cadena JSON incompleta".into()) };
        out.push(byte);
        if byte == b'\\' {
            let Some(escape) = reader.next_byte()? else { return Err("cadena JSON incompleta".into()) };
            out.push(escape);
            if escape == b'u' {
                for _ in 0..4 {
                    let Some(hex) = reader.next_byte()? else { return Err("cadena JSON incompleta".into()) };
                    out.push(hex);
                }
            }
        } else if byte == b'"' {
            return Ok(());
        }
    }
}

fn pretty_raw_value<R: Read>(reader: &mut ByteReader<R>, depth: usize, out: &mut Vec<u8>) -> Result<(), String> {
    let Some(byte) = reader.next_non_ws()? else { return Err("valor JSON incompleto".into()) };
    match byte {
        b'{' => {
            let Some(next) = reader.next_non_ws()? else { return Err("objeto JSON incompleto".into()) };
            if next == b'}' {
                out.extend_from_slice(b"{}");
                return Ok(());
            }
            reader.put_back(next);
            out.extend_from_slice(b"{\n");
            loop {
                let Some(quote) = reader.next_non_ws()? else { return Err("objeto JSON incompleto".into()) };
                if quote != b'"' {
                    return Err("clave JSON inválida".into());
                }
                put_indent(out, depth + 1);
                copy_raw_string(reader, out)?;
                let Some(colon) = reader.next_non_ws()? else { return Err("objeto JSON incompleto".into()) };
                if colon != b':' {
                    return Err("falta ':' en meta.json".into());
                }
                out.extend_from_slice(b": ");
                pretty_raw_value(reader, depth + 1, out)?;
                let Some(sep) = reader.next_non_ws()? else { return Err("objeto JSON incompleto".into()) };
                if sep == b'}' {
                    out.push(b'\n');
                    put_indent(out, depth);
                    out.push(b'}');
                    return Ok(());
                }
                if sep != b',' {
                    return Err("separador JSON inválido".into());
                }
                out.extend_from_slice(b",\n");
            }
        }
        b'[' => {
            let Some(next) = reader.next_non_ws()? else { return Err("arreglo JSON incompleto".into()) };
            if next == b']' {
                out.extend_from_slice(b"[]");
                return Ok(());
            }
            reader.put_back(next);
            out.extend_from_slice(b"[\n");
            loop {
                put_indent(out, depth + 1);
                pretty_raw_value(reader, depth + 1, out)?;
                let Some(sep) = reader.next_non_ws()? else { return Err("arreglo JSON incompleto".into()) };
                if sep == b']' {
                    out.push(b'\n');
                    put_indent(out, depth);
                    out.push(b']');
                    return Ok(());
                }
                if sep != b',' {
                    return Err("separador JSON inválido".into());
                }
                out.extend_from_slice(b",\n");
            }
        }
        b'"' => copy_raw_string(reader, out),
        _ => {
            let mut current = Some(byte);
            loop {
                let b = match current.take() {
                    Some(b) => b,
                    None => match reader.next_byte()? {
                        Some(b) => b,
                        None => break,
                    },
                };
                if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                    break;
                }
                if matches!(b, b',' | b']' | b'}') {
                    reader.put_back(b);
                    break;
                }
                out.push(b);
            }
            Ok(())
        }
    }
}

fn insert_meta_value(map: &mut BTreeMap<String, Box<RawValue>>, key: &str, value: &Value) -> Result<(), String> {
    let encoded = serde_json::to_string(value).map_err(|e| e.to_string())?;
    let raw = RawValue::from_string(encoded).map_err(|e| e.to_string())?;
    map.insert(key.to_string(), raw);
    Ok(())
}

/// `meta.json` for a save: keeps unknown fields (v4 editors may add some) as raw slices and refreshes ours.
pub fn merged_meta(previous: &str, title: &str, now_ms: u64) -> Result<String, String> {
    let mut meta: BTreeMap<String, Box<RawValue>> = match serde_json::from_str(previous) {
        Ok(map) => map,
        Err(_) if serde_json::from_str::<serde::de::IgnoredAny>(previous).is_ok() => BTreeMap::new(),
        Err(e) => return Err(format!("meta.json inválido: {e}")),
    };
    let version = JsonHeader::parse(previous).map(|header| header.version).unwrap_or(FORMAT_VERSION).max(FORMAT_VERSION);
    insert_meta_value(&mut meta, "version", &json!(version))?;
    let clean_title = if title.trim().is_empty() { "Untitled Note" } else { title.trim() };
    insert_meta_value(&mut meta, "title", &json!(clean_title))?;
    insert_meta_value(&mut meta, "updatedAt", &json!(now_ms))?;
    insert_meta_value(&mut meta, "app", &json!("capy"))?;
    let mut out = Vec::new();
    out.push(b'{');
    if !meta.is_empty() {
        out.push(b'\n');
        for (index, (key, raw)) in meta.iter().enumerate() {
            if index > 0 {
                out.extend_from_slice(b",\n");
            }
            out.extend_from_slice(b"  ");
            let key_json = serde_json::to_string(key).map_err(|e| e.to_string())?;
            out.extend_from_slice(key_json.as_bytes());
            out.extend_from_slice(b": ");
            let mut bytes = raw.get().as_bytes();
            let mut reader = ByteReader::new(&mut bytes);
            pretty_raw_value(&mut reader, 1, &mut out)?;
        }
        out.push(b'\n');
    }
    out.push(b'}');
    String::from_utf8(out).map_err(|e| e.to_string())
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn version_value(version: Option<&Value>) -> u64 {
    match version {
        None => FORMAT_VERSION,
        Some(value) => value.as_u64().unwrap_or(MAX_DOC_VERSION + 1),
    }
}

/// Missing version is v3; any present value that is not a non-negative integer is an unknown future version.
pub fn version_of(value: &Value) -> u64 {
    let Some(obj) = value.as_object() else { return FORMAT_VERSION };
    version_value(obj.get("version"))
}

#[derive(Default)]
enum VersionField {
    #[default]
    Missing,
    Valid(u64),
    Invalid,
}

impl VersionField {
    fn resolve(&self) -> u64 {
        match self {
            VersionField::Missing => FORMAT_VERSION,
            VersionField::Valid(version) => *version,
            VersionField::Invalid => MAX_DOC_VERSION + 1,
        }
    }
}

impl<'de> Deserialize<'de> for VersionField {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct FieldVisitor;
        impl<'de> Visitor<'de> for FieldVisitor {
            type Value = VersionField;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON field")
            }

            fn visit_u64<E>(self, value: u64) -> Result<VersionField, E> {
                Ok(VersionField::Valid(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<VersionField, E> {
                Ok(if value >= 0 { VersionField::Valid(value as u64) } else { VersionField::Invalid })
            }

            fn visit_bool<E>(self, _: bool) -> Result<VersionField, E> {
                Ok(VersionField::Invalid)
            }

            fn visit_f64<E>(self, _: f64) -> Result<VersionField, E> {
                Ok(VersionField::Invalid)
            }

            fn visit_str<E>(self, _: &str) -> Result<VersionField, E> {
                Ok(VersionField::Invalid)
            }

            fn visit_string<E>(self, _: String) -> Result<VersionField, E> {
                Ok(VersionField::Invalid)
            }

            fn visit_unit<E>(self) -> Result<VersionField, E> {
                Ok(VersionField::Invalid)
            }

            fn visit_none<E>(self) -> Result<VersionField, E> {
                Ok(VersionField::Invalid)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<VersionField, A::Error>
            where
                A: SeqAccess<'de>,
            {
                while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
                Ok(VersionField::Invalid)
            }

            fn visit_map<A>(self, mut map: A) -> Result<VersionField, A::Error>
            where
                A: MapAccess<'de>,
            {
                while map.next_key::<serde::de::IgnoredAny>()?.is_some() {
                    let _: serde::de::IgnoredAny = map.next_value()?;
                }
                Ok(VersionField::Invalid)
            }
        }
        deserializer.deserialize_any(FieldVisitor)
    }
}

#[derive(Default)]
struct TitleField(Option<String>);

impl<'de> Deserialize<'de> for TitleField {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct FieldVisitor;
        impl<'de> Visitor<'de> for FieldVisitor {
            type Value = TitleField;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON field")
            }

            fn visit_str<E>(self, value: &str) -> Result<TitleField, E> {
                Ok(TitleField(Some(value.to_string())))
            }

            fn visit_string<E>(self, value: String) -> Result<TitleField, E> {
                Ok(TitleField(Some(value)))
            }

            fn visit_bool<E>(self, _: bool) -> Result<TitleField, E> {
                Ok(TitleField(None))
            }

            fn visit_i64<E>(self, _: i64) -> Result<TitleField, E> {
                Ok(TitleField(None))
            }

            fn visit_u64<E>(self, _: u64) -> Result<TitleField, E> {
                Ok(TitleField(None))
            }

            fn visit_f64<E>(self, _: f64) -> Result<TitleField, E> {
                Ok(TitleField(None))
            }

            fn visit_unit<E>(self) -> Result<TitleField, E> {
                Ok(TitleField(None))
            }

            fn visit_none<E>(self) -> Result<TitleField, E> {
                Ok(TitleField(None))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<TitleField, A::Error>
            where
                A: SeqAccess<'de>,
            {
                while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
                Ok(TitleField(None))
            }

            fn visit_map<A>(self, mut map: A) -> Result<TitleField, A::Error>
            where
                A: MapAccess<'de>,
            {
                while map.next_key::<serde::de::IgnoredAny>()?.is_some() {
                    let _: serde::de::IgnoredAny = map.next_value()?;
                }
                Ok(TitleField(None))
            }
        }
        deserializer.deserialize_any(FieldVisitor)
    }
}

enum HeaderKey {
    Version,
    Title,
    Other,
}

struct HeaderKeySeed;

impl<'de> DeserializeSeed<'de> for HeaderKeySeed {
    type Value = HeaderKey;

    fn deserialize<D>(self, deserializer: D) -> Result<HeaderKey, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct KeyVisitor;
        impl<'de> Visitor<'de> for KeyVisitor {
            type Value = HeaderKey;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON object key")
            }

            fn visit_str<E>(self, value: &str) -> Result<HeaderKey, E> {
                Ok(match value {
                    "version" => HeaderKey::Version,
                    "title" => HeaderKey::Title,
                    _ => HeaderKey::Other,
                })
            }

            fn visit_string<E>(self, value: String) -> Result<HeaderKey, E> {
                Ok(match value.as_str() {
                    "version" => HeaderKey::Version,
                    "title" => HeaderKey::Title,
                    _ => HeaderKey::Other,
                })
            }
        }
        deserializer.deserialize_str(KeyVisitor)
    }
}

/// Only the fields Rust needs from doc.json or meta.json; every other field is ignored without allocating.
#[derive(Debug, Clone)]
pub(crate) struct JsonHeader {
    pub version: u64,
    pub title: String,
}

impl JsonHeader {
    fn neutral() -> Self {
        Self { version: FORMAT_VERSION, title: String::new() }
    }

    /// `None` means the text is not valid JSON. Valid non-object JSON behaves like version 3.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        serde_json::from_str::<Self>(text).ok()
    }
}

impl<'de> Deserialize<'de> for JsonHeader {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct HeaderVisitor;
        impl<'de> Visitor<'de> for HeaderVisitor {
            type Value = JsonHeader;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON value")
            }

            fn visit_map<A>(self, mut map: A) -> Result<JsonHeader, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut version = VersionField::Missing;
                let mut title = TitleField(None);
                let mut seen_version = false;
                let mut seen_title = false;
                while let Some(key) = map.next_key_seed(HeaderKeySeed)? {
                    match key {
                        HeaderKey::Version if !seen_version => {
                            version = map.next_value()?;
                            seen_version = true;
                        }
                        HeaderKey::Version => {
                            let _: serde::de::IgnoredAny = map.next_value()?;
                            version = VersionField::Invalid;
                        }
                        HeaderKey::Title if !seen_title => {
                            title = map.next_value()?;
                            seen_title = true;
                        }
                        _ => {
                            let _: serde::de::IgnoredAny = map.next_value()?;
                        }
                    }
                }
                Ok(JsonHeader { version: version.resolve(), title: title.0.unwrap_or_default() })
            }

            fn visit_bool<E>(self, _: bool) -> Result<JsonHeader, E> {
                Ok(JsonHeader::neutral())
            }

            fn visit_i64<E>(self, _: i64) -> Result<JsonHeader, E> {
                Ok(JsonHeader::neutral())
            }

            fn visit_u64<E>(self, _: u64) -> Result<JsonHeader, E> {
                Ok(JsonHeader::neutral())
            }

            fn visit_f64<E>(self, _: f64) -> Result<JsonHeader, E> {
                Ok(JsonHeader::neutral())
            }

            fn visit_str<E>(self, _: &str) -> Result<JsonHeader, E> {
                Ok(JsonHeader::neutral())
            }

            fn visit_string<E>(self, _: String) -> Result<JsonHeader, E> {
                Ok(JsonHeader::neutral())
            }

            fn visit_unit<E>(self) -> Result<JsonHeader, E> {
                Ok(JsonHeader::neutral())
            }

            fn visit_none<E>(self) -> Result<JsonHeader, E> {
                Ok(JsonHeader::neutral())
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<JsonHeader, A::Error>
            where
                A: SeqAccess<'de>,
            {
                while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
                Ok(JsonHeader::neutral())
            }
        }
        deserializer.deserialize_any(HeaderVisitor)
    }
}

fn future_version_error(version: u64) -> String {
    format!("la nota usa una versión más nueva ({version}) y esta versión de capy no puede guardarla")
}

pub fn check_version(version: u64) -> Result<(), String> {
    if version > MAX_DOC_VERSION {
        return Err(future_version_error(version));
    }
    Ok(())
}

pub fn payload_version(payload: &Payload) -> u64 {
    let doc_version = JsonHeader::parse(&payload.doc_json).map(|header| header.version).unwrap_or(FORMAT_VERSION);
    let meta_version = JsonHeader::parse(&payload.meta).map(|header| header.version).unwrap_or(FORMAT_VERSION);
    doc_version.max(meta_version)
}

/// Refuses to rewrite a note saved by a newer editor, which would drop fields capy does not know.
pub fn ensure_writable(payload: &Payload) -> Result<(), String> {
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

fn read_entry_checked<R: Read>(entry: &mut R, declared: u64, name: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut reader = CountingReader { inner: entry, declared, read: 0, name };
    reader.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn read_entry_string<R: Read>(entry: &mut R, declared: u64, name: &str) -> Result<Option<String>, String> {
    Ok(String::from_utf8(read_entry_checked(entry, declared, name)?).ok())
}

fn copy_entry_checked<R: Read>(entry: &mut R, declared: u64, name: &str, dest: &Path) -> Result<u64, String> {
    let result = (|| -> Result<u64, String> {
        let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
        let mut reader = CountingReader { inner: entry, declared, read: 0, name };
        let copied = std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())?;
        Ok(copied)
    })();
    if result.is_err() {
        let _ = fs::remove_file(dest);
    }
    result
}

struct KeyIs(&'static str);

impl<'de> DeserializeSeed<'de> for KeyIs {
    type Value = bool;

    fn deserialize<D>(self, deserializer: D) -> Result<bool, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct KeyVisitor(&'static str);
        impl<'de> Visitor<'de> for KeyVisitor {
            type Value = bool;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON object key")
            }

            fn visit_str<E>(self, value: &str) -> Result<bool, E> {
                Ok(value == self.0)
            }

            fn visit_string<E>(self, value: String) -> Result<bool, E> {
                Ok(value == self.0)
            }
        }
        deserializer.deserialize_str(KeyVisitor(self.0))
    }
}

const VERSION_SCAN_BYTES: u64 = 1024 * 1024;

enum VersionToken {
    Valid(u64),
    Invalid,
}

impl<'de> Deserialize<'de> for VersionToken {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct TokenVisitor;
        impl<'de> Visitor<'de> for TokenVisitor {
            type Value = VersionToken;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a non-negative integer version")
            }

            fn visit_u64<E>(self, value: u64) -> Result<VersionToken, E> {
                Ok(VersionToken::Valid(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<VersionToken, E> {
                Ok(if value >= 0 { VersionToken::Valid(value as u64) } else { VersionToken::Invalid })
            }

            fn visit_bool<E>(self, _: bool) -> Result<VersionToken, E> {
                Ok(VersionToken::Invalid)
            }

            fn visit_f64<E>(self, _: f64) -> Result<VersionToken, E> {
                Ok(VersionToken::Invalid)
            }

            fn visit_str<E>(self, _: &str) -> Result<VersionToken, E> {
                Ok(VersionToken::Invalid)
            }

            fn visit_string<E>(self, _: String) -> Result<VersionToken, E> {
                Ok(VersionToken::Invalid)
            }

            fn visit_unit<E>(self) -> Result<VersionToken, E> {
                Ok(VersionToken::Invalid)
            }

            fn visit_none<E>(self) -> Result<VersionToken, E> {
                Ok(VersionToken::Invalid)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<VersionToken, A::Error>
            where
                A: SeqAccess<'de>,
            {
                while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
                Ok(VersionToken::Invalid)
            }

            fn visit_map<A>(self, mut map: A) -> Result<VersionToken, A::Error>
            where
                A: MapAccess<'de>,
            {
                while map.next_key::<serde::de::IgnoredAny>()?.is_some() {
                    let _: serde::de::IgnoredAny = map.next_value()?;
                }
                Ok(VersionToken::Invalid)
            }
        }
        deserializer.deserialize_any(TokenVisitor)
    }
}

const VERSION_MARKER: &str = "capy-version-duplicate";

#[derive(Default)]
struct VersionInfo {
    seen: bool,
    version: Option<u64>,
    duplicate: bool,
}

struct VersionProbeSeed<'a>(&'a mut VersionInfo);

impl<'de> DeserializeSeed<'de> for VersionProbeSeed<'_> {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> Result<(), D::Error>
    where
        D: Deserializer<'de>,
    {
        struct VersionVisitor<'a>(&'a mut VersionInfo);
        impl<'de> Visitor<'de> for VersionVisitor<'_> {
            type Value = ();

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A>(self, mut map: A) -> Result<(), A::Error>
            where
                A: MapAccess<'de>,
            {
                while let Some(is_version) = map.next_key_seed(KeyIs("version"))? {
                    if is_version {
                        if self.0.seen {
                            self.0.duplicate = true;
                            let _: serde::de::IgnoredAny = map.next_value()?;
                            return Err(serde::de::Error::custom(VERSION_MARKER));
                        }
                        let token = map.next_value::<VersionToken>()?;
                        self.0.seen = true;
                        self.0.version = Some(match token {
                            VersionToken::Valid(version) => version,
                            VersionToken::Invalid => MAX_DOC_VERSION + 1,
                        });
                    } else {
                        let _: serde::de::IgnoredAny = map.next_value()?;
                    }
                }
                Ok(())
            }

            fn visit_bool<E>(self, _: bool) -> Result<(), E> {
                Ok(())
            }

            fn visit_i64<E>(self, _: i64) -> Result<(), E> {
                Ok(())
            }

            fn visit_u64<E>(self, _: u64) -> Result<(), E> {
                Ok(())
            }

            fn visit_f64<E>(self, _: f64) -> Result<(), E> {
                Ok(())
            }

            fn visit_str<E>(self, _: &str) -> Result<(), E> {
                Ok(())
            }

            fn visit_string<E>(self, _: String) -> Result<(), E> {
                Ok(())
            }

            fn visit_unit<E>(self) -> Result<(), E> {
                Ok(())
            }

            fn visit_none<E>(self) -> Result<(), E> {
                Ok(())
            }

            fn visit_seq<A>(self, _: A) -> Result<(), A::Error>
            where
                A: SeqAccess<'de>,
            {
                Ok(())
            }
        }
        deserializer.deserialize_any(VersionVisitor(self.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VersionRead {
    Found(u64),
    Missing,
    Oversized,
    Unknown,
}

fn read_version_probe<R: Read>(reader: &mut R, declared: u64, name: &str) -> VersionRead {
    let mut counting = CountingReader { inner: reader, declared, read: 0, name };
    let mut deserializer = serde_json::Deserializer::from_reader(&mut counting);
    let mut info = VersionInfo::default();
    let result = VersionProbeSeed(&mut info).deserialize(&mut deserializer);
    if info.duplicate {
        return VersionRead::Found(MAX_DOC_VERSION + 1);
    }
    match result {
        Ok(()) => info.version.map(VersionRead::Found).unwrap_or(VersionRead::Missing),
        Err(_) => info.version.map(VersionRead::Found).unwrap_or(VersionRead::Unknown),
    }
}

pub(crate) fn read_version_from<R: Read>(reader: &mut R, declared: u64, name: &str) -> VersionRead {
    if declared > MAX_UNCOMPRESSED_BYTES {
        let limit = declared.min(VERSION_SCAN_BYTES);
        let mut limited = (&mut *reader).take(VERSION_SCAN_BYTES);
        match read_version_probe(&mut limited, limit, name) {
            VersionRead::Found(version) => VersionRead::Found(version),
            _ => VersionRead::Oversized,
        }
    } else {
        read_version_probe(reader, declared, name)
    }
}

fn json_version_entry<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> VersionRead {
    let mut entry = match zip.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return VersionRead::Missing,
        Err(_) => return VersionRead::Unknown,
    };
    let declared = entry.size();
    read_version_from(&mut entry, declared, name)
}

fn source_version_from_zip<R: Read + Seek>(mut zip: ZipArchive<R>) -> u64 {
    let meta = json_version_entry(&mut zip, "meta.json");
    let doc = json_version_entry(&mut zip, "doc.json");
    let meta_version = match meta {
        VersionRead::Found(version) => version,
        VersionRead::Missing => FORMAT_VERSION,
        VersionRead::Oversized | VersionRead::Unknown => MAX_DOC_VERSION + 1,
    };
    let meta_allows_fallback = matches!(meta, VersionRead::Found(version) if version <= MAX_DOC_VERSION);
    let doc_version = match doc {
        VersionRead::Found(version) => version,
        VersionRead::Missing => FORMAT_VERSION,
        VersionRead::Unknown => MAX_DOC_VERSION + 1,
        VersionRead::Oversized => {
            if meta_allows_fallback {
                FORMAT_VERSION
            } else {
                MAX_DOC_VERSION + 1
            }
        }
    };
    meta_version.max(doc_version)
}

/// Source version of an archive on disk, read without unpacking its assets. Unreadable means future.
pub fn source_version(archive: &Path) -> u64 {
    let Ok(meta) = fs::metadata(archive) else { return MAX_DOC_VERSION + 1 };
    if meta.len() == 0 {
        return FORMAT_VERSION;
    }
    let Ok(file) = fs::File::open(archive) else { return MAX_DOC_VERSION + 1 };
    let Ok(zip) = ZipArchive::new(file) else { return MAX_DOC_VERSION + 1 };
    source_version_from_zip(zip)
}

pub fn source_version_from_bytes(bytes: &[u8]) -> u64 {
    if bytes.is_empty() {
        return FORMAT_VERSION;
    }
    let Ok(zip) = ZipArchive::new(Cursor::new(bytes)) else { return MAX_DOC_VERSION + 1 };
    source_version_from_zip(zip)
}

/// Validates unsafe names and returns each asset once. Only identical staged/export duplicates are skipped;
/// the same staged file pointing to a different export name is an error.
pub fn unique_payload_assets(payload: &Payload) -> Result<Vec<&PayloadAsset>, String> {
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

pub fn staged_assets_bytes(stage: &Path, assets: &[&PayloadAsset]) -> u64 {
    let assets_dir = stage.join("assets");
    assets
        .iter()
        .filter_map(|asset| fs::metadata(assets_dir.join(&asset.staged_name)).ok())
        .fold(0u64, |total, meta| total.saturating_add(meta.len()))
}

struct ByteReader<'a, R: Read> {
    inner: &'a mut R,
    buf: [u8; 8192],
    pos: usize,
    len: usize,
    pushed: Option<u8>,
}

impl<'a, R: Read> ByteReader<'a, R> {
    fn new(inner: &'a mut R) -> Self {
        Self { inner, buf: [0; 8192], pos: 0, len: 0, pushed: None }
    }

    fn next_byte(&mut self) -> Result<Option<u8>, String> {
        if let Some(byte) = self.pushed.take() {
            return Ok(Some(byte));
        }
        if self.pos >= self.len {
            self.len = self.inner.read(&mut self.buf).map_err(|e| e.to_string())?;
            self.pos = 0;
            if self.len == 0 {
                return Ok(None);
            }
        }
        let byte = self.buf[self.pos];
        self.pos += 1;
        Ok(Some(byte))
    }

    fn put_back(&mut self, byte: u8) {
        self.pushed = Some(byte);
    }

    fn next_non_ws(&mut self) -> Result<Option<u8>, String> {
        loop {
            match self.next_byte()? {
                Some(b' ' | b'\n' | b'\r' | b'\t') => continue,
                other => return Ok(other),
            }
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct JsonStats {
    pub raw_bytes: u64,
    pub values: u64,
    pub string_bytes: u64,
    pub line_breaks: u64,
    pub blocks: u64,
    pub table_cells: u64,
    pub chips: u64,
}

impl JsonStats {
    fn accumulate(&mut self, other: &JsonStats) {
        self.raw_bytes = self.raw_bytes.saturating_add(other.raw_bytes);
        self.values = self.values.saturating_add(other.values);
        self.string_bytes = self.string_bytes.saturating_add(other.string_bytes);
        self.line_breaks = self.line_breaks.saturating_add(other.line_breaks);
        self.blocks = self.blocks.saturating_add(other.blocks);
        self.table_cells = self.table_cells.saturating_add(other.table_cells);
        self.chips = self.chips.saturating_add(other.chips);
    }
}

pub(crate) fn conservative_json_stats(raw_bytes: u64) -> JsonStats {
    JsonStats { raw_bytes, values: raw_bytes, ..Default::default() }
}

#[derive(PartialEq, Eq)]
enum JsonWord {
    Type,
    Chip,
    Image,
    Blocks,
    Rows,
    Other,
}

fn hex_digit(byte: u8) -> Option<u32> {
    match byte {
        b'0'..=b'9' => Some((byte - b'0') as u32),
        b'a'..=b'f' => Some((byte - b'a' + 10) as u32),
        b'A'..=b'F' => Some((byte - b'A' + 10) as u32),
        _ => None,
    }
}

fn read_json_word<R: Read>(reader: &mut ByteReader<R>, stats: &mut JsonStats) -> Result<JsonWord, String> {
    let mut buf = [0u8; 8];
    let mut len = 0usize;
    let mut overflow = false;
    loop {
        let Some(byte) = reader.next_byte()? else { return Err("cadena JSON incompleta".into()) };
        if byte == b'"' {
            break;
        }
        let decoded = if byte == b'\\' {
            let Some(escape) = reader.next_byte()? else { return Err("cadena JSON incompleta".into()) };
            match escape {
                b'"' | b'\\' | b'/' => Some(escape),
                b'b' => Some(0x08),
                b'f' => Some(0x0c),
                b'n' => Some(b'\n'),
                b'r' => Some(b'\r'),
                b't' => Some(b'\t'),
                b'u' => {
                    let mut code = 0u32;
                    for _ in 0..4 {
                        let Some(hex) = reader.next_byte()? else { return Err("cadena JSON incompleta".into()) };
                        let Some(value) = hex_digit(hex) else { return Err("escape unicode inválido".into()) };
                        code = code * 16 + value;
                    }
                    if code <= 0x7f {
                        Some(code as u8)
                    } else {
                        stats.string_bytes = stats.string_bytes.saturating_add(if code <= 0x7ff { 2 } else { 3 });
                        None
                    }
                }
                _ => return Err("escape JSON inválido".into()),
            }
        } else {
            Some(byte)
        };
        match decoded {
            Some(value) => {
                stats.string_bytes = stats.string_bytes.saturating_add(1);
                if value == b'\n' {
                    stats.line_breaks = stats.line_breaks.saturating_add(1);
                }
                if !overflow && len < buf.len() {
                    buf[len] = value;
                    len += 1;
                } else {
                    overflow = true;
                }
            }
            None => overflow = true,
        }
    }
    if overflow {
        return Ok(JsonWord::Other);
    }
    Ok(match &buf[..len] {
        b"type" => JsonWord::Type,
        b"chip" => JsonWord::Chip,
        b"image" => JsonWord::Image,
        b"blocks" => JsonWord::Blocks,
        b"rows" => JsonWord::Rows,
        _ => JsonWord::Other,
    })
}

const MAX_JSON_SCAN_DEPTH: u32 = 128;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArrayRole {
    Normal,
    Blocks,
    Rows,
    RowCells,
}

fn scan_literal<R: Read>(reader: &mut ByteReader<R>, rest: &[u8]) -> Result<(), String> {
    for expected in rest {
        let Some(byte) = reader.next_byte()? else { return Err("literal JSON incompleto".into()) };
        if byte != *expected {
            return Err("literal JSON inválido".into());
        }
    }
    Ok(())
}

fn scan_number<R: Read>(reader: &mut ByteReader<R>, first: u8) -> Result<(), String> {
    let mut current = Some(first);
    loop {
        let byte = match current.take() {
            Some(byte) => byte,
            None => match reader.next_byte()? {
                Some(byte) => byte,
                None => break,
            },
        };
        if matches!(byte, b' ' | b'\n' | b'\r' | b'\t') {
            break;
        }
        if matches!(byte, b',' | b']' | b'}') {
            reader.put_back(byte);
            break;
        }
        if !matches!(byte, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') {
            return Err("número JSON inválido".into());
        }
    }
    Ok(())
}

fn scan_value<R: Read>(reader: &mut ByteReader<R>, stats: &mut JsonStats, depth: u32) -> Result<(), String> {
    if depth >= MAX_JSON_SCAN_DEPTH {
        return Err("JSON demasiado anidado".into());
    }
    let Some(byte) = reader.next_non_ws()? else { return Err("valor JSON incompleto".into()) };
    match byte {
        b'{' => scan_object(reader, stats, depth + 1),
        b'[' => scan_array_body(reader, stats, depth + 1, ArrayRole::Normal),
        b'"' => {
            stats.values = stats.values.saturating_add(1);
            let _ = read_json_word(reader, stats)?;
            Ok(())
        }
        b't' => {
            stats.values = stats.values.saturating_add(1);
            scan_literal(reader, b"rue")
        }
        b'f' => {
            stats.values = stats.values.saturating_add(1);
            scan_literal(reader, b"alse")
        }
        b'n' => {
            stats.values = stats.values.saturating_add(1);
            scan_literal(reader, b"ull")
        }
        b'-' | b'0'..=b'9' => {
            stats.values = stats.values.saturating_add(1);
            scan_number(reader, byte)
        }
        _ => Err("valor JSON inválido".into()),
    }
}

fn scan_member_with_role<R: Read>(
    reader: &mut ByteReader<R>,
    stats: &mut JsonStats,
    depth: u32,
    role: ArrayRole,
) -> Result<(), String> {
    let Some(first) = reader.next_non_ws()? else { return Err("valor JSON incompleto".into()) };
    if first == b'[' {
        scan_array_body(reader, stats, depth + 1, role)
    } else {
        reader.put_back(first);
        scan_value(reader, stats, depth)
    }
}

fn scan_type_member<R: Read>(reader: &mut ByteReader<R>, stats: &mut JsonStats, depth: u32) -> Result<(), String> {
    let Some(first) = reader.next_non_ws()? else { return Err("valor JSON incompleto".into()) };
    if first == b'"' {
        stats.values = stats.values.saturating_add(1);
        let word = read_json_word(reader, stats)?;
        if matches!(word, JsonWord::Chip | JsonWord::Image) {
            stats.chips = stats.chips.saturating_add(1);
        }
        Ok(())
    } else {
        reader.put_back(first);
        scan_value(reader, stats, depth)
    }
}

fn scan_object<R: Read>(reader: &mut ByteReader<R>, stats: &mut JsonStats, depth: u32) -> Result<(), String> {
    if depth >= MAX_JSON_SCAN_DEPTH {
        return Err("JSON demasiado anidado".into());
    }
    stats.values = stats.values.saturating_add(1);
    let Some(mut token) = reader.next_non_ws()? else { return Err("objeto JSON incompleto".into()) };
    if token == b'}' {
        return Ok(());
    }
    loop {
        if token != b'"' {
            return Err("clave JSON inválida".into());
        }
        let key = read_json_word(reader, stats)?;
        stats.values = stats.values.saturating_add(1);
        let Some(colon) = reader.next_non_ws()? else { return Err("objeto JSON incompleto".into()) };
        if colon != b':' {
            return Err("falta ':' en objeto JSON".into());
        }
        match key {
            JsonWord::Blocks => scan_member_with_role(reader, stats, depth, ArrayRole::Blocks)?,
            JsonWord::Rows => scan_member_with_role(reader, stats, depth, ArrayRole::Rows)?,
            JsonWord::Type => scan_type_member(reader, stats, depth)?,
            _ => scan_value(reader, stats, depth)?,
        }
        let Some(sep) = reader.next_non_ws()? else { return Err("objeto JSON incompleto".into()) };
        if sep == b'}' {
            return Ok(());
        }
        if sep != b',' {
            return Err("separador JSON inválido".into());
        }
        let Some(next) = reader.next_non_ws()? else { return Err("objeto JSON incompleto".into()) };
        if next == b'}' {
            return Err("coma final en objeto JSON".into());
        }
        token = next;
    }
}

fn scan_array_body<R: Read>(reader: &mut ByteReader<R>, stats: &mut JsonStats, depth: u32, role: ArrayRole) -> Result<(), String> {
    if depth >= MAX_JSON_SCAN_DEPTH {
        return Err("JSON demasiado anidado".into());
    }
    stats.values = stats.values.saturating_add(1);
    let Some(mut token) = reader.next_non_ws()? else { return Err("arreglo JSON incompleto".into()) };
    if token == b']' {
        return Ok(());
    }
    loop {
        match role {
            ArrayRole::Blocks => stats.blocks = stats.blocks.saturating_add(1),
            ArrayRole::RowCells => stats.table_cells = stats.table_cells.saturating_add(1),
            _ => {}
        }
        if role == ArrayRole::Rows && token == b'[' {
            scan_array_body(reader, stats, depth + 1, ArrayRole::RowCells)?;
        } else {
            reader.put_back(token);
            scan_value(reader, stats, depth)?;
        }
        let Some(sep) = reader.next_non_ws()? else { return Err("arreglo JSON incompleto".into()) };
        if sep == b']' {
            return Ok(());
        }
        if sep != b',' {
            return Err("separador JSON inválido".into());
        }
        let Some(next) = reader.next_non_ws()? else { return Err("arreglo JSON incompleto".into()) };
        if next == b']' {
            return Err("coma final en arreglo JSON".into());
        }
        token = next;
    }
}

pub(crate) fn scan_json_stream<R: Read>(reader: &mut R, declared: u64, name: &str) -> Result<JsonStats, String> {
    let mut counting = CountingReader { inner: reader, declared, read: 0, name };
    let mut bytes = ByteReader::new(&mut counting);
    let mut stats = JsonStats { raw_bytes: declared, ..Default::default() };
    let Some(first) = bytes.next_non_ws()? else { return Err("JSON vacío".into()) };
    bytes.put_back(first);
    scan_value(&mut bytes, &mut stats, 0)?;
    while let Some(byte) = bytes.next_byte()? {
        if !matches!(byte, b' ' | b'\n' | b'\r' | b'\t') {
            return Err("datos extra en JSON".into());
        }
    }
    Ok(stats)
}

#[cfg(test)]
pub(crate) fn scan_json_bytes(bytes: &[u8], name: &str) -> Result<JsonStats, String> {
    let mut reader = Cursor::new(bytes);
    scan_json_stream(&mut reader, bytes.len() as u64, name)
}

pub(crate) fn scan_json_file(path: &Path, name: &str) -> Result<JsonStats, String> {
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
    scan_json_stream(&mut file, meta.len(), name)
}

fn scan_entry_stats<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Option<Result<JsonStats, String>> {
    let mut entry = match zip.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return None,
        Err(error) => return Some(Err(error.to_string())),
    };
    let declared = entry.size();
    Some(scan_json_stream(&mut entry, declared, name))
}

pub fn draft_memory_needed(path: &Path) -> Result<u64, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.file_type().is_file() {
        return Err("el borrador no es un archivo regular".into());
    }
    let len = meta.len();
    let stats = scan_json_file(path, "draft.json").unwrap_or_else(|_| conservative_json_stats(len));
    Ok(estimated_draft_memory(&stats))
}

/// Refuses to load a draft whose structural memory estimate does not fit in RAM.
pub fn ensure_draft_memory(path: &Path) -> Result<(), String> {
    ensure_free_memory_with(draft_memory_needed(path)?, default_open_memory)
}

fn inspect_zip<R: Read + Seek>(mut zip: ZipArchive<R>, memory: impl FnOnce() -> Result<(u64, u64), String>) -> Result<Inspection, String> {
    let entries = zip.len();
    let mut compressed_bytes = 0u64;
    let mut uncompressed_bytes = 0u64;
    let mut meta_declared = 0u64;
    let mut markdown_declared = 0u64;
    let mut largest = LargestAsset::default();
    let mut asset_count = 0usize;
    let mut doc_declared = None;
    let mut file_warnings = Vec::new();
    for i in 0..entries {
        let entry = zip.by_index_raw(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        let compressed = entry.compressed_size();
        let bytes = entry.size();
        compressed_bytes = compressed_bytes.saturating_add(compressed);
        uncompressed_bytes = uncompressed_bytes.saturating_add(bytes);
        if bytes > largest.bytes {
            largest = LargestAsset { name: name.clone(), bytes };
        }
        if !entry.is_dir() {
            match name.as_str() {
                "meta.json" => meta_declared = meta_declared.saturating_add(bytes),
                "doc.json" => doc_declared = Some(bytes),
                "note.md" => markdown_declared = markdown_declared.saturating_add(bytes),
                _ => {}
            }
        }
        if entry.is_dir() || !name.starts_with("assets/") {
            continue;
        }
        asset_count += 1;
        let limit = asset_limit(&name);
        if bytes > limit {
            file_warnings.push(format!("El archivo {name} supera el umbral de {} MB para su tipo.", limit / 1024 / 1024));
        }
    }
    let doc_too_big = doc_declared.is_some_and(|size| size > MAX_UNCOMPRESSED_BYTES);
    let mut doc_stats = JsonStats::default();
    let mut chip_count = None;
    if let Some(size) = doc_declared {
        if doc_too_big {
            doc_stats = conservative_json_stats(size);
        } else {
            match scan_entry_stats(&mut zip, "doc.json") {
                Some(Ok(stats)) => {
                    chip_count = Some(stats.chips as usize);
                    doc_stats = stats;
                }
                _ => doc_stats = conservative_json_stats(size),
            }
        }
    }
    let meta_stats = if meta_declared > 0 {
        match scan_entry_stats(&mut zip, "meta.json") {
            Some(Ok(stats)) => stats,
            _ => conservative_json_stats(meta_declared),
        }
    } else {
        JsonStats::default()
    };
    let needed_memory = estimated_doc_memory(&doc_stats, markdown_declared)
        .saturating_add(estimated_json_memory(&meta_stats));
    let memory_warning = match memory() {
        Ok((_total, available)) if needed_memory > available / 2 => Some(format!(
            "La nota necesita unos {} MB de memoria para abrirse y hay {} MB libres.",
            megabytes_ceil(needed_memory),
            available / MIB
        )),
        _ => None,
    };
    let ratio = if compressed_bytes > 0 { uncompressed_bytes as f64 / compressed_bytes as f64 } else { 0.0 };
    let mut warnings = Vec::new();
    if compressed_bytes > MAX_ARCHIVE_BYTES {
        warnings.push(format!("La nota comprimida supera el umbral de {} MB.", MAX_ARCHIVE_BYTES / 1024 / 1024));
    }
    if uncompressed_bytes > MAX_UNCOMPRESSED_BYTES {
        warnings.push(format!("La nota descomprimida supera el umbral de {} MB.", MAX_UNCOMPRESSED_BYTES / 1024 / 1024));
    }
    if let Some(warning) = memory_warning {
        warnings.push(warning);
    }
    if doc_too_big {
        warnings.push("doc.json muy grande: no se escaneó para contar adjuntos.".into());
    }
    if let Some(chips) = chip_count {
        if chips > MAX_ASSETS {
            warnings.push(format!("La nota tiene más de {MAX_ASSETS} adjuntos ({chips})."));
        }
    } else if asset_count > MAX_ASSETS * 4 {
        warnings.push(format!("La nota tiene más de {} archivos en assets ({asset_count}).", MAX_ASSETS * 4));
    }
    warnings.extend(file_warnings);
    if ratio > MAX_COMPRESSION_RATIO as f64 {
        warnings.push(format!("La nota tiene una ratio de compresión superior a {MAX_COMPRESSION_RATIO}:1."));
    }
    Ok(Inspection { entries, compressed_bytes, uncompressed_bytes, largest, ratio, warnings })
}

/// Reads the zip central directory plus a streamed scan of doc.json (never materializing it) to report sizes and warning thresholds before extracting.
pub fn inspect(archive: &Path) -> Result<Inspection, String> {
    let size = fs::metadata(archive).map_err(|e| format!("no se puede leer la nota: {e}"))?.len();
    if size == 0 {
        return Ok(Inspection::default());
    }
    let file = fs::File::open(archive).map_err(|e| format!("no se puede leer la nota: {e}"))?;
    let zip = ZipArchive::new(file).map_err(|e| format!("la nota no es un zip válido: {e}"))?;
    inspect_zip(zip, system_memory)
}

pub(crate) fn inspect_bytes_with_memory(bytes: &[u8], memory: impl FnOnce() -> Result<(u64, u64), String>) -> Result<Inspection, String> {
    if bytes.is_empty() {
        return Ok(Inspection::default());
    }
    let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("la nota no es un zip válido: {e}"))?;
    inspect_zip(zip, memory)
}

pub fn inspect_bytes(bytes: &[u8]) -> Result<Inspection, String> {
    inspect_bytes_with_memory(bytes, system_memory)
}

/// Extracts `archive` into `stage`: assets to `stage/assets/load-NN-<name>`, the history to
/// `stage/history.bundle`. Rejects unsafe paths, lying headers and insufficient free space.
pub fn unpack(archive: &Path, stage: &Path) -> Result<Contents, String> {
    unpack_with_memory(archive, stage, default_open_memory)
}

pub(crate) fn unpack_with_memory(
    archive: &Path,
    stage: &Path,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<Contents, String> {
    let size = fs::metadata(archive).map_err(|e| format!("no se puede leer la nota: {e}"))?.len();
    let assets_dir = stage.join("assets");
    if size == 0 {
        fs::create_dir_all(&assets_dir).map_err(|e| e.to_string())?;
        return Ok(Contents::default());
    }

    let file = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("la nota no es un zip válido: {e}"))?;
    let mut declared_total = 0u64;
    let mut markdown_declared = 0u64;
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|e| e.to_string())?;
        if entry.enclosed_name().is_none() {
            return Err(format!("ruta insegura dentro de la nota: {}", entry.name()));
        }
        declared_total = declared_total.saturating_add(entry.size());
        if entry.name() == "note.md" {
            markdown_declared = markdown_declared.saturating_add(entry.size());
        }
    }
    ensure_free_space(stage, size.saturating_add(declared_total))?;
    let mut doc_stats = JsonStats::default();
    let mut meta_stats = JsonStats::default();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let declared = entry.size();
        match name.as_str() {
            "doc.json" => {
                let stats = scan_json_stream(&mut entry, declared, &name).unwrap_or_else(|_| conservative_json_stats(declared));
                doc_stats.accumulate(&stats);
            }
            "meta.json" => {
                let stats = scan_json_stream(&mut entry, declared, &name).unwrap_or_else(|_| conservative_json_stats(declared));
                meta_stats.accumulate(&stats);
            }
            _ => {}
        }
    }
    let needed_memory = estimated_doc_memory(&doc_stats, markdown_declared)
        .saturating_add(estimated_json_memory(&meta_stats));
    ensure_free_memory_with(needed_memory, memory)?;
    fs::create_dir_all(&assets_dir).map_err(|e| e.to_string())?;

    let mut contents = Contents::default();
    let mut index = 0usize;
    let mut seen_assets = HashSet::new();
    let mut meta_parse_failed = false;
    let mut doc_parse_failed = false;
    let mut meta_header = JsonHeader { version: FORMAT_VERSION, title: String::new() };
    let mut doc_header: Option<JsonHeader> = None;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let declared = entry.size();
        if name.starts_with("assets/") {
            let base = name.rsplit('/').next().unwrap_or_default().to_string();
            if !is_plain_name(&base) || !seen_assets.insert(name.clone()) {
                continue;
            }
            index += 1;
            let staged_name = format!("load-{index:02}-{base}");
            let size_bytes = copy_entry_checked(&mut entry, declared, &name, &assets_dir.join(&staged_name))?;
            contents.assets.push(Asset { archive_path: name, asset_name: base, staged_name, size_bytes });
            continue;
        }
        if name == "history.bundle" {
            copy_entry_checked(&mut entry, declared, &name, &stage.join("history.bundle"))?;
            contents.has_history = true;
            continue;
        }
        if !matches!(name.as_str(), "meta.json" | "doc.json" | "note.md") {
            continue;
        }
        match name.as_str() {
            "meta.json" => match read_entry_string(&mut entry, declared, &name)? {
                Some(text) => match JsonHeader::parse(&text) {
                    Some(header) => {
                        meta_header = header;
                        contents.meta = text;
                    }
                    None => meta_parse_failed = true,
                },
                None => meta_parse_failed = true,
            },
            "doc.json" => match read_entry_string(&mut entry, declared, &name)? {
                Some(text) => match JsonHeader::parse(&text) {
                    Some(header) => {
                        doc_header = Some(header);
                        contents.doc_json = Some(text);
                    }
                    None => doc_parse_failed = true,
                },
                None => doc_parse_failed = true,
            },
            _ => contents.markdown = String::from_utf8_lossy(&read_entry_checked(&mut entry, declared, &name)?).into_owned(),
        }
    }
    contents.source_version = if meta_parse_failed || doc_parse_failed {
        MAX_DOC_VERSION + 1
    } else {
        meta_header.version.max(doc_header.as_ref().map(|header| header.version).unwrap_or(FORMAT_VERSION))
    };
    contents.title = meta_header.title;
    Ok(contents)
}

/// Writes the archive atomically (temp file + rename). Assets come from `stage/assets`.
pub fn pack(target: &Path, stage: &Path, payload: &Payload, bundle: Option<&Path>) -> Result<(), String> {
    ensure_writable(payload)?;
    let assets = unique_payload_assets(payload)?;
    if target.exists() {
        check_version(source_version(target))?;
    }
    let parent = target.parent().ok_or("ruta inválida")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut needed = (payload.markdown.len() + payload.doc_json.len() + 1024) as u64;
    needed = needed.saturating_add(staged_assets_bytes(stage, &assets));
    if let Some(bundle) = bundle.filter(|b| b.is_file()) {
        needed = needed.saturating_add(fs::metadata(bundle).map(|m| m.len()).unwrap_or(0));
    }
    ensure_free_space(parent, needed)?;
    let tmp = parent.join(format!(".{}.tmp.{}", target.file_name().and_then(|n| n.to_str()).unwrap_or("note"), std::process::id()));
    let result = write_zip(&tmp, stage, payload, &assets, bundle).and_then(|_| fs::rename(&tmp, target).map_err(|e| e.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn write_zip(tmp: &Path, stage: &Path, payload: &Payload, assets: &[&PayloadAsset], bundle: Option<&Path>) -> Result<(), String> {
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut zip = ZipWriter::new(fs::File::create(tmp).map_err(|e| e.to_string())?);
    let err = |e: zip::result::ZipError| e.to_string();
    let io = |e: std::io::Error| e.to_string();

    zip.start_file("note.md", deflated).map_err(err)?;
    zip.write_all(payload.markdown.as_bytes()).map_err(io)?;
    zip.start_file("doc.json", deflated).map_err(err)?;
    zip.write_all(payload.doc_json.as_bytes()).map_err(io)?;
    let meta = merged_meta(&payload.meta, &payload.title, now_ms())?;
    zip.start_file("meta.json", deflated).map_err(err)?;
    zip.write_all(meta.as_bytes()).map_err(io)?;
    if let Some(bundle) = bundle.filter(|b| b.is_file()) {
        let mut file = fs::File::open(bundle).map_err(io)?;
        zip.start_file("history.bundle", stored).map_err(err)?;
        std::io::copy(&mut file, &mut zip).map_err(io)?;
    }
    for asset in assets {
        let Ok(mut file) = fs::File::open(stage.join("assets").join(&asset.staged_name)) else { continue };
        let options = if ALREADY_COMPRESSED.contains(&extension(&asset.export_name).as_str()) { stored } else { deflated };
        zip.start_file(format!("assets/{}", asset.export_name), options).map_err(err)?;
        std::io::copy(&mut file, &mut zip).map_err(io)?;
    }
    zip.finish().map_err(err)?.sync_all().map_err(io)
}

/// The document of a new, empty note titled after its file name.
pub fn empty_payload(title: &str) -> Payload {
    let doc = json!({ "version": FORMAT_VERSION, "title": title, "blocks": [{ "id": "b-init-1", "type": "paragraph", "children": [] }] });
    Payload { markdown: String::new(), doc_json: serde_json::to_string_pretty(&doc).unwrap_or_default(), meta: "{}".into(), title: title.into(), assets: vec![] }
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
