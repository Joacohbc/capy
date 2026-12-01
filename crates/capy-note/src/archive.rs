//! The `.capynote` zip (.docs/notes.md): `note.md`, `doc.json`, `meta.json`, `history.bundle` and
//! `assets/NN-name.ext`. Same layout as Herdr's `.hnote`, so both open each other's files.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const FORMAT_VERSION: u64 = 3;
pub const MAX_ARCHIVE_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_UNCOMPRESSED_BYTES: u64 = 300 * 1024 * 1024;
pub const MAX_ASSETS: usize = 20;
/// The biggest single asset (a video); images and audio have lower limits, see [`media_limit`].
pub const MAX_ASSET_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_AUDIO_BYTES: u64 = 20 * 1024 * 1024;

pub const IMAGE_EXTS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"];
/// Video and audio make a note format version 4 (.docs/notes.md); Herdr only reads images.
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

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub archive_path: String,
    pub asset_name: String,
    pub staged_name: String,
    pub size_bytes: u64,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    pub title: String,
    pub doc_json: Option<Value>,
    pub markdown: String,
    pub meta: Value,
    pub assets: Vec<Asset>,
    pub has_history: bool,
}

/// What gets written: the serialized document plus staged files and their names in `assets/`.
#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Payload {
    pub markdown: String,
    pub doc_json: String,
    #[serde(default)]
    pub meta: Value,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub assets: Vec<PayloadAsset>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PayloadAsset {
    pub staged_name: String,
    pub export_name: String,
}

/// A bare file name: no separators, no `..`, not hidden.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains('/') && !name.contains('\\') && !name.contains('\0')
}

fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// `meta.json` for a save: keeps unknown fields (v4 editors may add some) and refreshes ours.
pub fn merged_meta(previous: &Value, title: &str, now_ms: u64) -> Value {
    let mut meta = previous.as_object().cloned().unwrap_or_default();
    let version = meta.get("version").and_then(Value::as_u64).unwrap_or(FORMAT_VERSION).max(FORMAT_VERSION);
    meta.insert("version".into(), json!(version));
    meta.insert("title".into(), json!(if title.trim().is_empty() { "Untitled Note" } else { title.trim() }));
    meta.insert("updatedAt".into(), json!(now_ms));
    meta.insert("app".into(), json!("capy"));
    Value::Object(meta)
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Extracts `archive` into `stage`: assets to `stage/assets/load-NN-<name>`, the history to
/// `stage/history.bundle`. Rejects unsafe paths and archives over the size limits.
pub fn unpack(archive: &Path, stage: &Path) -> Result<Contents, String> {
    let size = fs::metadata(archive).map_err(|e| format!("no se puede leer la nota: {e}"))?.len();
    if size > MAX_ARCHIVE_BYTES {
        return Err(format!("la nota supera {} MB", MAX_ARCHIVE_BYTES / 1024 / 1024));
    }
    let assets_dir = stage.join("assets");
    fs::create_dir_all(&assets_dir).map_err(|e| e.to_string())?;
    if size == 0 {
        return Ok(Contents { meta: json!({}), ..Default::default() });
    }

    let file = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("la nota no es un zip válido: {e}"))?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|e| e.to_string())?;
        if entry.enclosed_name().is_none() {
            return Err(format!("ruta insegura dentro de la nota: {}", entry.name()));
        }
        total += entry.size();
        if total > MAX_UNCOMPRESSED_BYTES {
            return Err("la nota descomprimida supera el límite".into());
        }
    }

    let mut contents = Contents { meta: json!({}), ..Default::default() };
    let mut index = 0usize;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        match name.as_str() {
            "meta.json" | "doc.json" | "note.md" | "history.bundle" => {
                entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            }
            _ if name.starts_with("assets/") => {
                let base = name.rsplit('/').next().unwrap_or_default().to_string();
                if !is_plain_name(&base) || index >= MAX_ASSETS || entry.size() > MAX_ASSET_BYTES {
                    continue;
                }
                entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                index += 1;
                let staged_name = format!("load-{index:02}-{base}");
                fs::write(assets_dir.join(&staged_name), &bytes).map_err(|e| e.to_string())?;
                contents.assets.push(Asset { archive_path: name, asset_name: base, staged_name, size_bytes: bytes.len() as u64 });
                continue;
            }
            _ => continue,
        }
        match name.as_str() {
            "meta.json" => contents.meta = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({})),
            "doc.json" => contents.doc_json = serde_json::from_slice(&bytes).ok(),
            "note.md" => contents.markdown = String::from_utf8_lossy(&bytes).into_owned(),
            _ => {
                fs::write(stage.join("history.bundle"), &bytes).map_err(|e| e.to_string())?;
                contents.has_history = true;
            }
        }
    }
    contents.title = contents.meta.get("title").and_then(Value::as_str).unwrap_or_default().to_string();
    Ok(contents)
}

/// Writes the archive atomically (temp file + rename). Assets come from `stage/assets`.
pub fn pack(target: &Path, stage: &Path, payload: &Payload, bundle: Option<&Path>) -> Result<(), String> {
    let parent = target.parent().ok_or("ruta inválida")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(".{}.tmp.{}", target.file_name().and_then(|n| n.to_str()).unwrap_or("note"), std::process::id()));
    let result = write_zip(&tmp, stage, payload, bundle).and_then(|_| fs::rename(&tmp, target).map_err(|e| e.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn write_zip(tmp: &Path, stage: &Path, payload: &Payload, bundle: Option<&Path>) -> Result<(), String> {
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut zip = ZipWriter::new(fs::File::create(tmp).map_err(|e| e.to_string())?);
    let err = |e: zip::result::ZipError| e.to_string();
    let io = |e: std::io::Error| e.to_string();

    zip.start_file("note.md", deflated).map_err(err)?;
    zip.write_all(payload.markdown.as_bytes()).map_err(io)?;
    zip.start_file("doc.json", deflated).map_err(err)?;
    zip.write_all(payload.doc_json.as_bytes()).map_err(io)?;
    let meta = merged_meta(&payload.meta, &payload.title, now_ms());
    zip.start_file("meta.json", deflated).map_err(err)?;
    zip.write_all(serde_json::to_string_pretty(&meta).unwrap_or_default().as_bytes()).map_err(io)?;
    if let Some(bundle) = bundle.filter(|b| b.is_file()) {
        zip.start_file("history.bundle", stored).map_err(err)?;
        zip.write_all(&fs::read(bundle).map_err(io)?).map_err(io)?;
    }
    for asset in &payload.assets {
        if !is_plain_name(&asset.staged_name) || !is_plain_name(&asset.export_name) {
            return Err(format!("nombre de imagen inválido: {}", asset.export_name));
        }
        let Ok(bytes) = fs::read(stage.join("assets").join(&asset.staged_name)) else { continue };
        let options = if ALREADY_COMPRESSED.contains(&extension(&asset.export_name).as_str()) { stored } else { deflated };
        zip.start_file(format!("assets/{}", asset.export_name), options).map_err(err)?;
        zip.write_all(&bytes).map_err(io)?;
    }
    zip.finish().map_err(err)?.sync_all().map_err(io)
}

/// The document of a new, empty note titled after its file name.
pub fn empty_payload(title: &str) -> Payload {
    let doc = json!({ "version": FORMAT_VERSION, "title": title, "blocks": [{ "id": "b-init-1", "type": "paragraph", "children": [] }] });
    Payload { markdown: String::new(), doc_json: serde_json::to_string_pretty(&doc).unwrap_or_default(), meta: json!({}), title: title.into(), assets: vec![] }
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
