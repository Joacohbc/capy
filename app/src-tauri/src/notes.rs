//! Tauri side of `.capynote` notes (.docs/notes.md). Each note panel owns a staging folder named
//! after its panel id; images travel by path (`note_asset_bytes`/`note_media_bytes`) or raw bodies, never as JSON.

use capy_note::archive::{self, Contents, Payload, PayloadAsset};
use capy_core::space_memory::{self, Turn};
use capy_note::history::{self, Status};
use capy_rpc::local::is_plain_name;
use capy_rpc::ops::Exported;
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use tauri::ipc::Response;
use tauri::State;

use crate::workspace::Workspaces;

fn root() -> PathBuf {
    capy_core::state::state_dir().join("notes")
}

fn stage(token: &str) -> Result<PathBuf, String> {
    capy_note::stage_dir(&root(), token)
}

const CACHED_REMOTE: &str = ".remote.capynote";
const CACHED_REMOTE_META: &str = ".remote.capynote.json";
const ORIGINAL_ARCHIVE: &str = ".original.capynote";
const REMOTE_SOURCE_META: &str = ".remote-source.json";
const HISTORY_ERROR_FILE: &str = ".history-error";

fn history_error_marker(dir: &Path) -> Option<String> {
    fs::read_to_string(dir.join(HISTORY_ERROR_FILE)).ok()
}

fn history_bundle_for_save(dir: &Path, repo: &Path, payload: &Payload, message: &str) -> Result<Option<PathBuf>, String> {
    let original = dir.join("history.bundle");
    if !history::available() {
        return Ok(original.is_file().then_some(original));
    }
    if history_error_marker(dir).is_some() && history::status(repo).current.is_none() {
        return Ok(original.is_file().then_some(original));
    }
    history::checkpoint(repo, dir, payload, message)?;
    let _ = fs::remove_file(dir.join(HISTORY_ERROR_FILE));
    let out = dir.join("out.bundle");
    if history::export(repo, &out)? { Ok(Some(out)) } else { Ok(None) }
}

fn checkpoint_history(dir: &Path, payload: &Payload, message: &str) -> Result<(), String> {
    if !history::available() {
        return Ok(());
    }
    let repo = dir.join("repo");
    if history_error_marker(dir).is_some() && history::status(&repo).current.is_none() {
        return Ok(());
    }
    history::checkpoint(&repo, dir, payload, message)?;
    let _ = fs::remove_file(dir.join(HISTORY_ERROR_FILE));
    Ok(())
}

fn history_status(dir: &Path) -> Result<Status, String> {
    if let Some(error) = history_error_marker(dir) {
        return Err(error);
    }
    Ok(history::status(&dir.join("repo")))
}

fn history_jump(dir: &Path, hash: &str) -> Result<Contents, String> {
    if let Some(error) = history_error_marker(dir) {
        return Err(error);
    }
    history::jump(&dir.join("repo"), dir, hash)
}

fn remote_cache_reusable(meta: Option<&Value>, path: &str, current_version: Option<&capy_core::files::Version>) -> bool {
    let (Some(meta), Some(current_version)) = (meta, current_version) else { return false };
    if meta.get("path").and_then(Value::as_str) != Some(path) {
        return false;
    }
    meta.get("version") == serde_json::to_value(current_version).ok().as_ref()
}

fn write_remote_cache_meta(dir: &Path, path: &str, version: &capy_core::files::Version) -> Result<(), String> {
    let meta = serde_json::json!({ "path": path, "version": version });
    fs::write(dir.join(CACHED_REMOTE_META), serde_json::to_vec(&meta).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn discard_remote_cache(dir: &Path) {
    let _ = fs::remove_file(dir.join(CACHED_REMOTE));
    let _ = fs::remove_file(dir.join(CACHED_REMOTE_META));
}

fn read_remote_source_meta(dir: &Path) -> Option<Value> {
    fs::read(dir.join(REMOTE_SOURCE_META)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok())
}

fn write_remote_source_meta(dir: &Path, path: &str, version: &capy_core::files::Version) -> Result<(), String> {
    let meta = serde_json::json!({ "path": path, "version": version });
    fs::write(dir.join(REMOTE_SOURCE_META), serde_json::to_vec(&meta).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn existing_source_version(
    path: &str,
    remote: Option<&dyn capy_rpc::Workspace>,
) -> Result<(Option<u64>, Option<capy_core::files::Version>), String> {
    if path.is_empty() {
        return Ok((None, None));
    }
    match remote {
        None => {
            let target = Path::new(path);
            if target.is_file() { Ok((Some(archive::source_version(target)), None)) } else { Ok((None, None)) }
        }
        Some(ws) => {
            let version = ws.file_version(path.to_string())?;
            if version.is_none() {
                return Ok((None, None));
            }
            let bytes = ws.note_file_bytes(path.to_string())?;
            Ok((Some(archive::source_version_from_bytes(&bytes)), version))
        }
    }
}

fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> impl std::future::Future<Output = Result<T, String>> {
    async move { tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())? }
}

struct DraftKeySeed;

impl<'de> DeserializeSeed<'de> for DraftKeySeed {
    type Value = bool;

    fn deserialize<D>(self, deserializer: D) -> Result<bool, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct KeyVisitor;
        impl<'de> Visitor<'de> for KeyVisitor {
            type Value = bool;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON object key")
            }

            fn visit_str<E>(self, value: &str) -> Result<bool, E> {
                Ok(value == "path")
            }

            fn visit_string<E>(self, value: String) -> Result<bool, E> {
                Ok(value == "path")
            }
        }
        deserializer.deserialize_str(KeyVisitor)
    }
}

struct DraftPathValue(Option<String>);

impl<'de> Deserialize<'de> for DraftPathValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ValueVisitor;
        impl<'de> Visitor<'de> for ValueVisitor {
            type Value = DraftPathValue;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON value")
            }

            fn visit_str<E>(self, value: &str) -> Result<DraftPathValue, E> {
                Ok(DraftPathValue(Some(value.to_string())))
            }

            fn visit_string<E>(self, value: String) -> Result<DraftPathValue, E> {
                Ok(DraftPathValue(Some(value)))
            }

            fn visit_bool<E>(self, _: bool) -> Result<DraftPathValue, E> {
                Ok(DraftPathValue(None))
            }

            fn visit_i64<E>(self, _: i64) -> Result<DraftPathValue, E> {
                Ok(DraftPathValue(None))
            }

            fn visit_u64<E>(self, _: u64) -> Result<DraftPathValue, E> {
                Ok(DraftPathValue(None))
            }

            fn visit_f64<E>(self, _: f64) -> Result<DraftPathValue, E> {
                Ok(DraftPathValue(None))
            }

            fn visit_unit<E>(self) -> Result<DraftPathValue, E> {
                Ok(DraftPathValue(None))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<DraftPathValue, A::Error>
            where
                A: SeqAccess<'de>,
            {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(DraftPathValue(None))
            }

            fn visit_map<A>(self, mut map: A) -> Result<DraftPathValue, A::Error>
            where
                A: MapAccess<'de>,
            {
                while map.next_key::<IgnoredAny>()?.is_some() {
                    let _: IgnoredAny = map.next_value()?;
                }
                Ok(DraftPathValue(None))
            }
        }
        deserializer.deserialize_any(ValueVisitor)
    }
}

struct DraftPathProbe(Option<String>);

impl<'de> Deserialize<'de> for DraftPathProbe {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ProbeVisitor;
        impl<'de> Visitor<'de> for ProbeVisitor {
            type Value = DraftPathProbe;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON value")
            }

            fn visit_map<A>(self, mut map: A) -> Result<DraftPathProbe, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut path = None;
                let mut seen = false;
                while let Some(is_path) = map.next_key_seed(DraftKeySeed)? {
                    if is_path && !seen {
                        path = map.next_value::<DraftPathValue>()?.0;
                        seen = true;
                    } else {
                        let _: IgnoredAny = map.next_value()?;
                    }
                }
                Ok(DraftPathProbe(path))
            }

            fn visit_bool<E>(self, _: bool) -> Result<DraftPathProbe, E> {
                Ok(DraftPathProbe(None))
            }

            fn visit_i64<E>(self, _: i64) -> Result<DraftPathProbe, E> {
                Ok(DraftPathProbe(None))
            }

            fn visit_u64<E>(self, _: u64) -> Result<DraftPathProbe, E> {
                Ok(DraftPathProbe(None))
            }

            fn visit_f64<E>(self, _: f64) -> Result<DraftPathProbe, E> {
                Ok(DraftPathProbe(None))
            }

            fn visit_str<E>(self, _: &str) -> Result<DraftPathProbe, E> {
                Ok(DraftPathProbe(None))
            }

            fn visit_string<E>(self, _: String) -> Result<DraftPathProbe, E> {
                Ok(DraftPathProbe(None))
            }

            fn visit_unit<E>(self) -> Result<DraftPathProbe, E> {
                Ok(DraftPathProbe(None))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<DraftPathProbe, A::Error>
            where
                A: SeqAccess<'de>,
            {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(DraftPathProbe(None))
            }
        }
        deserializer.deserialize_any(ProbeVisitor)
    }
}

/// Reads only `path` from draft.json without parsing the rest into a Value.
fn draft_path_of(file: &Path) -> Option<String> {
    let file = fs::File::open(file).ok()?;
    let mut deserializer = serde_json::Deserializer::from_reader(std::io::BufReader::new(file));
    let probe = DraftPathProbe::deserialize(&mut deserializer).ok()?;
    deserializer.end().ok()?;
    Some(probe.0.unwrap_or_default())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    stage_dir: String,
    contents: Option<Contents>,
    draft: Option<String>,
    source_version: u64,
    history: bool,
    history_error: Option<String>,
    /// What the file said when it was read; `note_save` refuses to replace anything else.
    version: Option<String>,
}

#[derive(Serialize)]
pub struct Saved {
    #[serde(flatten)]
    status: Status,
    /// What the file says now.
    version: Option<String>,
    /// Someone else changed it since `expected`: nothing was written.
    conflict: bool,
    /// In a conflict: what the file says now is in the history of the memory, so replacing it loses nothing.
    kept: bool,
}

/// A mark of what the file says, or None if there is none.
fn version_now(path: &str, remote: Option<&dyn capy_rpc::Workspace>) -> Result<Option<String>, String> {
    let version = match remote {
        Some(ws) => ws.file_version(path.to_string())?,
        None => match capy_core::files::current_version(Path::new(path)) {
            None if Path::new(path).symlink_metadata().is_ok() => return Err(format!("no se pudo leer {path} para saber si cambió, así que no se guardó")),
            version => version,
        },
    };
    Ok(version.map(mark))
}

fn mark(version: capy_core::files::Version) -> String {
    format!("{:016x}", version.hash.0)
}

/// Creates an empty note, refusing to replace an existing file on either side.
#[tauri::command]
pub async fn note_create(path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<String, String> {
    let ws = ws.get(host.as_deref())?;
    blocking(move || create_note(&*ws, path, &root())).await
}

/// Reads the zip central directory to warn before opening a note. Remote archives are cached once in stage.
#[tauri::command]
pub async fn note_inspect(token: String, path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<archive::Inspection, String> {
    let remote = host.as_deref().filter(|h| !h.is_empty()).map(|h| ws.get(Some(h))).transpose()?;
    blocking(move || {
        let dir = stage(&token)?;
        inspect_note(&dir, path, remote.as_deref())
    })
    .await
}

fn inspect_note(dir: &Path, path: String, remote: Option<&dyn capy_rpc::Workspace>) -> Result<archive::Inspection, String> {
    if draft_path_of(&dir.join("draft.json")).is_some_and(|draft_path| draft_path == path) {
        return Ok(archive::Inspection::default());
    }
    match remote {
        None => archive::inspect(Path::new(&path)),
        Some(ws) => {
            let version = ws.file_version(path.clone())?;
            let bytes = ws.note_file_bytes(path.clone())?;
            let inspection = archive::inspect_bytes(&bytes)?;
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            archive::ensure_free_space(dir, bytes.len() as u64)?;
            fs::write(dir.join(CACHED_REMOTE), &bytes).map_err(|e| e.to_string())?;
            match version {
                Some(version) => write_remote_cache_meta(dir, &path, &version)?,
                None => {
                    let _ = fs::remove_file(dir.join(CACHED_REMOTE_META));
                }
            }
            Ok(inspection)
        }
    }
}

/// Packs an empty archive in `scratch` and writes it to `path` on `ws`, unless `path` exists.
fn create_note(ws: &dyn capy_rpc::Workspace, path: String, scratch: &Path) -> Result<String, String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if ws.file_version(path.clone())?.is_some() {
        return Err(format!("ya existe: {path}"));
    }
    fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = scratch.join(format!(".new-{}-{n}.capynote", std::process::id()));
    let _ = fs::remove_file(&tmp);
    archive::create(&tmp, scratch)?;
    let bytes = fs::read(&tmp).map_err(|e| e.to_string());
    let _ = fs::remove_file(&tmp);
    ws.write_bytes_atomic(path.clone(), bytes?)?;
    Ok(path)
}

/// Opens `path` into the panel's local staging folder (downloading remote archives via `capy-rpc`),
/// or returns the unsaved draft left there.
#[tauri::command]
pub async fn note_open(token: String, path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<Opened, String> {
    let remote = host.as_deref().filter(|h| !h.is_empty()).map(|h| ws.get(Some(h))).transpose()?;
    blocking(move || {
        let dir = stage(&token)?;
        open_note(&dir, path, remote.as_deref())
    })
    .await
}

fn open_note(dir: &Path, path: String, remote: Option<&dyn capy_rpc::Workspace>) -> Result<Opened, String> {
    let draft_file = dir.join("draft.json");
    let draft_path = draft_path_of(&draft_file);
    let history = history::available();
    if draft_path.as_deref() == Some(path.as_str()) {
        archive::ensure_draft_memory(&draft_file)?;
        let draft = fs::read_to_string(&draft_file).map_err(|e| e.to_string())?;
        discard_remote_cache(dir);
        let source_version = match remote {
            None => match existing_source_version(&path, None) {
                Ok((Some(version), _)) => version,
                Ok((None, _)) => archive::FORMAT_VERSION,
                Err(_) => archive::MAX_DOC_VERSION + 1,
            },
            Some(ws) => {
                let current = ws.file_version(path.clone()).ok().flatten();
                let meta = read_remote_source_meta(dir);
                if remote_cache_reusable(meta.as_ref(), &path, current.as_ref()) {
                    archive::read_source_version(dir)
                } else {
                    match existing_source_version(&path, Some(ws)) {
                        Ok((Some(version), version_meta)) => {
                            if let Some(version_meta) = version_meta {
                                write_remote_source_meta(dir, &path, &version_meta)?;
                            }
                            version
                        }
                        Ok((None, _)) => archive::FORMAT_VERSION,
                        Err(_) => archive::MAX_DOC_VERSION + 1,
                    }
                }
            }
        };
        archive::write_source_version(dir, source_version)?;
        return Ok(Opened {
            stage_dir: dir.to_string_lossy().into_owned(),
            contents: None,
            draft: Some(draft),
            source_version,
            history,
            history_error: history_error_marker(dir),
            version: None,
        });
    }
    if path.is_empty() {
        let _ = fs::remove_dir_all(dir);
        fs::create_dir_all(dir.join("assets")).map_err(|e| e.to_string())?;
        let source_version = archive::FORMAT_VERSION;
        archive::write_source_version(dir, source_version)?;
        return Ok(Opened {
            stage_dir: dir.to_string_lossy().into_owned(),
            contents: None,
            draft: None,
            source_version,
            history,
            history_error: history_error_marker(dir),
            version: None,
        });
    }
    let cached_remote = dir.join(CACHED_REMOTE);
    let cached_meta = fs::read(dir.join(CACHED_REMOTE_META)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let remote_version = match remote {
        Some(ws) => ws.file_version(path.clone())?,
        None => None,
    };
    let reuse_remote = remote.is_some() && cached_remote.is_file() && remote_cache_reusable(cached_meta.as_ref(), &path, remote_version.as_ref());
    if reuse_remote {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name == CACHED_REMOTE || name == CACHED_REMOTE_META {
                    continue;
                }
                let path = entry.path();
                if path.is_dir() {
                    let _ = fs::remove_dir_all(&path);
                } else {
                    let _ = fs::remove_file(&path);
                }
            }
        }
    } else {
        let _ = fs::remove_dir_all(dir);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    history::forget(&dir.join("repo"));
    // Read the archive once (local file or remote cache/download), validate and extract it from
    // those bytes, and keep the validated copy in staging for note_archive_bytes. This avoids a
    // second read and the TOCTOU window between note_open and the editor reading the file.
    let bytes = match remote {
        None => archive::read_file_checked(Path::new(&path), None).map_err(|e| format!("no se puede leer la nota: {e}"))?,
        Some(ws) => {
            let bytes = if reuse_remote {
                archive::read_file_checked(&cached_remote, None).map_err(|e| format!("no se puede leer la nota: {e}"))?
            } else {
                ws.note_file_bytes(path.clone())?
            };
            bytes
        }
    };
    discard_remote_cache(dir);
    let contents = match archive::unpack_bytes(&bytes, dir) {
        Ok(contents) => contents,
        Err(error) => {
            let _ = fs::remove_dir_all(dir);
            return Err(error);
        }
    };
    if let Err(error) = write_staged_0644(&dir.join(ORIGINAL_ARCHIVE), bytes.as_slice()) {
        let _ = fs::remove_dir_all(dir);
        return Err(error);
    }
    let version = format!("{:016x}", capy_core::files::fnv1a(&bytes).0);
    drop(bytes);
    let mut history_error = None;
    let _ = fs::remove_file(dir.join(HISTORY_ERROR_FILE));
    if contents.has_history && history {
        if let Err(e) = history::restore(&dir.join("repo"), &dir.join("history.bundle")) {
            eprintln!("capy: note history not restored: {e}");
            let _ = fs::write(dir.join(HISTORY_ERROR_FILE), &e);
            history_error = Some(e);
        }
    }
    let source_version = contents.source_version;
    archive::write_source_version(dir, source_version)?;
    if let Some(version) = remote_version.as_ref() {
        write_remote_source_meta(dir, &path, version)?;
    }
    Ok(Opened {
        stage_dir: dir.to_string_lossy().into_owned(),
        contents: Some(contents),
        draft: None,
        source_version,
        history,
        history_error,
        version: Some(version),
    })
}

fn create_private_dir(dir: &Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(dir).map_err(|e| e.to_string())?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())
}

fn write_private_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let parent = target.parent().ok_or("ruta inválida")?;
    let name = target.file_name().and_then(|n| n.to_str()).ok_or("ruta inválida")?;
    let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = parent.join(format!(".{name}.tmp.{}.{seq}", std::process::id()));
    let written = (|| -> Result<(), String> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        let mut file = options.open(&tmp).map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&tmp);
        return Err(error);
    }
    if let Err(error) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(error.to_string());
    }
    Ok(())
}

/// Keeps (or drops, with `null`) the draft snapshot keyed by document token. Clearing a draft
/// also removes the durable assets it owns.
fn write_draft_at(root: &Path, token: &str, draft: Option<String>) -> Result<(), String> {
    let file = capy_note::draft_file(root, token)?;
    match draft {
        Some(text) => {
            let parent = file.parent().ok_or("ruta inválida")?;
            create_private_dir(parent)?;
            archive::ensure_free_space(parent, text.len() as u64)?;
            write_private_atomic(&file, text.as_bytes())
        }
        None => {
            let result = fs::remove_file(&file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) });
            let assets = capy_note::draft_assets_dir(root, token)?;
            if fs::symlink_metadata(&assets).is_ok_and(|meta| meta.file_type().is_dir()) {
                let _ = fs::remove_dir_all(&assets);
            }
            result
        }
    }
}

fn read_draft_at(root: &Path, token: &str) -> Result<Option<String>, String> {
    let file = capy_note::draft_file(root, token)?;
    let meta = match fs::symlink_metadata(&file) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if !meta.file_type().is_file() {
        return Err("el borrador no es un archivo regular".into());
    }
    archive::ensure_draft_memory(&file)?;
    let mut handle = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(&file).map_err(|e| e.to_string())?;
    if !handle.metadata().map(|meta| meta.is_file()).unwrap_or(false) {
        return Err("el borrador no es un archivo regular".into());
    }
    let mut text = String::new();
    handle.read_to_string(&mut text).map_err(|e| e.to_string())?;
    Ok(Some(text))
}

fn save_draft_asset_at(root: &Path, token: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
    if !archive::is_plain_name(name) {
        return Err("nombre de adjunto inválido".into());
    }
    let dir = capy_note::draft_assets_dir(root, token)?;
    create_private_dir(&dir)?;
    archive::ensure_free_space(&dir, bytes.len() as u64)?;
    let target = dir.join(name);
    if target.parent() != Some(dir.as_path()) {
        return Err("nombre de adjunto inválido".into());
    }
    write_private_atomic(&target, bytes)
}

fn read_draft_asset_at(root: &Path, token: &str, name: &str) -> Result<Vec<u8>, String> {
    if !archive::is_plain_name(name) {
        return Err("nombre de adjunto inválido".into());
    }
    let dir = capy_note::draft_assets_dir(root, token)?;
    let target = dir.join(name);
    if target.parent() != Some(dir.as_path()) {
        return Err("nombre de adjunto inválido".into());
    }
    let meta = fs::symlink_metadata(&target).map_err(|e| format!("no se puede leer el adjunto: {e}"))?;
    if !meta.file_type().is_file() {
        return Err("el adjunto no es un archivo regular".into());
    }
    archive::ensure_free_memory(meta.len())?;
    let mut handle = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(&target).map_err(|e| format!("no se puede leer el adjunto: {e}"))?;
    if !handle.metadata().map(|meta| meta.is_file()).unwrap_or(false) {
        return Err("el adjunto no es un archivo regular".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    handle.read_to_end(&mut bytes).map_err(|e| format!("no se puede leer el adjunto: {e}"))?;
    Ok(bytes)
}

/// Keeps (or drops, with `null`) the unsaved state as opaque JSON text so it survives a UI restart.
#[tauri::command]
pub async fn note_draft(token: String, draft: Option<String>) -> Result<(), String> {
    blocking(move || write_draft_at(&root(), &token, draft)).await
}

#[tauri::command]
pub async fn note_draft_read(token: String) -> Result<Option<String>, String> {
    blocking(move || read_draft_at(&root(), &token)).await
}

/// Removes the legacy staging `draft.json` after CapyHost migrated it to `notes/drafts/`.
#[tauri::command]
pub async fn note_clear_staging_draft(token: String) -> Result<(), String> {
    blocking(move || {
        let file = stage(&token)?.join("draft.json");
        match fs::remove_file(&file) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    })
    .await
}

/// Persists one asset referenced by a draft so pasted images survive a UI restart.
#[tauri::command]
pub async fn note_draft_asset_save(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("se esperaban bytes".into()) };
    let header = |key: &str| request.headers().get(key).and_then(|v| v.to_str().ok()).map(str::to_string).ok_or(format!("falta el encabezado {key}"));
    let (token, name, bytes) = (header("token")?, header("name")?, bytes.clone());
    blocking(move || save_draft_asset_at(&root(), &token, &name, bytes.as_slice())).await
}

#[tauri::command]
pub async fn note_draft_asset_read(token: String, name: String) -> Result<Response, String> {
    blocking(move || read_draft_asset_at(&root(), &token, &name).map(Response::new)).await
}

fn unique_name(dir: &Path, name: &str) -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let mut candidate = format!("{nanos:08x}-{name}");
    let mut n = 1;
    while dir.join(&candidate).exists() {
        candidate = format!("{nanos:08x}-{n}-{name}");
        n += 1;
    }
    candidate
}

fn write_staged_0644(dest: &Path, mut reader: impl Read) -> Result<u64, String> {
    let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
    let copied = std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    fs::set_permissions(dest, fs::Permissions::from_mode(0o644)).map_err(|e| e.to_string())?;
    Ok(copied)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Staged {
    staged_name: String,
    size_bytes: u64,
}

fn stage_bytes_in(assets: &Path, name: &str, bytes: &[u8]) -> Result<Staged, String> {
    // Associated files may use any extension (carpinote's associated-file rules), so only the
    // plain-name check, non-empty check and free-space budget apply here.
    if !archive::is_plain_name(name) {
        return Err("nombre de adjunto inválido".into());
    }
    if bytes.is_empty() {
        return Err(format!("{name}: vacío"));
    }
    fs::create_dir_all(assets).map_err(|e| e.to_string())?;
    archive::ensure_free_space(assets, bytes.len() as u64)?;
    let staged_name = unique_name(assets, name);
    write_staged_0644(&assets.join(&staged_name), bytes)?;
    Ok(Staged { staged_name, size_bytes: bytes.len() as u64 })
}

/// Stages a pasted image, video, audio or associated file; the raw body is the file, headers carry `token` and `name`.
#[tauri::command]
pub async fn note_stage_bytes(request: tauri::ipc::Request<'_>) -> Result<Staged, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("se esperaban bytes".into()) };
    let header = |key: &str| request.headers().get(key).and_then(|v| v.to_str().ok()).map(str::to_string).ok_or(format!("falta el encabezado {key}"));
    let (token, name, bytes) = (header("token")?, header("name")?, bytes.clone());
    blocking(move || {
        let assets = stage(&token)?.join("assets");
        stage_bytes_in(&assets, &name, bytes.as_slice())
    })
    .await
}

/// Stages a local image, video or audio file (picked or dropped).
#[tauri::command]
pub async fn note_stage_file(token: String, path: String, name: String) -> Result<Staged, String> {
    blocking(move || {
        if !archive::is_plain_name(&name) {
            return Err("nombre de adjunto inválido".into());
        }
        let size = fs::metadata(&path).map_err(|e| format!("no se puede leer {path}: {e}"))?.len();
        if size == 0 {
            return Err(format!("{name}: vacío"));
        }
        let assets = stage(&token)?.join("assets");
        fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
        archive::ensure_free_space(&assets, size)?;
        let staged_name = unique_name(&assets, &name);
        let input = fs::File::open(&path).map_err(|e| format!("no se puede leer {path}: {e}"))?;
        write_staged_0644(&assets.join(&staged_name), input)?;
        Ok(Staged { staged_name, size_bytes: size })
    })
    .await
}

/// Serves the validated archive copy that `note_open` read and extracted, without reading the
/// source file again (memory is checked by `read_file_checked`).
#[tauri::command]
pub async fn note_archive_bytes(token: String) -> Result<Response, String> {
    blocking(move || {
        let dir = stage(&token)?;
        let bytes = archive::read_file_checked(&dir.join(ORIGINAL_ARCHIVE), None)
            .map_err(|e| format!("no se puede leer la nota abierta: {e}"))?;
        Ok(Response::new(bytes))
    })
    .await
}

/// Serves a staged attachment (image, media or associated file) with the note limits.
#[tauri::command]
pub async fn note_asset_bytes(token: String, name: String) -> Result<Response, String> {
    blocking(move || {
        if !archive::is_plain_name(&name) {
            return Err("nombre de adjunto inválido".into());
        }
        let dir = stage(&token)?;
        let bytes = archive::read_file_checked(&dir.join("assets").join(&name), None)
            .map_err(|e| format!("no se puede leer el adjunto {name}: {e}"))?;
        Ok(Response::new(bytes))
    })
    .await
}

/// Serves a picked or dropped media file with the note limits instead of the viewer byte cap.
#[tauri::command]
pub async fn note_media_bytes(path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<Response, String> {
    let remote = host.as_deref().filter(|h| !h.is_empty()).map(|h| ws.get(Some(h))).transpose()?;
    blocking(move || {
        let bytes = match remote {
            Some(ws) => ws.note_file_bytes(path)?,
            None => {
                if !Path::new(&path).is_absolute() {
                    return Err("ruta inválida".into());
                }
                archive::read_file_checked(Path::new(&path), None)?
            }
        };
        Ok(Response::new(bytes))
    })
    .await
}

/// Checkpoints and writes the archive with the history inside (local or remote).
#[tauri::command]
pub async fn note_save(token: String, path: String, payload: Payload, host: Option<String>, expected: Option<String>, ws: State<'_, Workspaces>) -> Result<Saved, String> {
    let remote = host.as_deref().filter(|h| !h.is_empty()).map(|h| ws.get(Some(h))).transpose()?;
    blocking(move || {
        let dir = stage(&token)?;
        save_note(&dir, path, payload, remote.as_deref(), expected.as_deref())
    })
    .await
}

/// `expected`: what the file said when it was opened. None: it is replaced, whatever it says.
fn save_note(dir: &Path, path: String, payload: Payload, remote: Option<&dyn capy_rpc::Workspace>, expected: Option<&str>) -> Result<Saved, String> {
    archive::ensure_writable(&payload)?;
    if remote.is_some() {
        let current = match remote {
            Some(ws) => ws.file_version(path.clone()).ok().flatten(),
            None => None,
        };
        let meta = read_remote_source_meta(dir);
        if remote_cache_reusable(meta.as_ref(), &path, current.as_ref()) {
            archive::check_version(archive::read_source_version(dir))?;
        } else if let (Some(version), version_meta) = existing_source_version(&path, remote)? {
            if let Some(version_meta) = version_meta {
                write_remote_source_meta(dir, &path, &version_meta)?;
            }
            archive::write_source_version(dir, version)?;
            archive::check_version(version)?;
        }
    } else if let Some(version) = existing_source_version(&path, remote)?.0 {
        archive::check_version(version)?;
    }
    archive::ensure_source_writable(dir)?;
    let repo = dir.join("repo");
    let bundle = history_bundle_for_save(dir, &repo, &payload, "Guardar")?;
    // Agents write in the topics of a memory too: nobody does from the check to the end (D84).
    let turn = if remote.is_none() { Turn::for_file(&space_memory::root(), Path::new(&path))? } else { None };
    if let Some(expected) = expected {
        let now = version_now(&path, remote)?;
        if now.as_deref().is_some_and(|now| now != expected) {
            let kept = turn.as_ref().is_some_and(|turn| turn.keep().inspect_err(|e| eprintln!("capy: the memory did not keep {path}: {e}")).is_ok());
            return Ok(Saved { status: history::status(&repo), version: now, conflict: true, kept });
        }
    }
    match remote {
        None => archive::pack(Path::new(&path), dir, &payload, bundle.as_deref())?,
        Some(ws) => {
            let tmp = dir.join(".out.capynote");
            archive::pack(&tmp, dir, &payload, bundle.as_deref())?;
            let size = fs::metadata(&tmp).map_err(|e| e.to_string())?.len();
            if size > capy_rpc::MAX_NOTE_ARCHIVE_BYTES as u64 {
                let _ = fs::remove_file(&tmp);
                return Err(format!(
                    "la nota es demasiado grande para enviarla: supera {} MB",
                    capy_rpc::MAX_NOTE_ARCHIVE_BYTES / 1024 / 1024
                ));
            }
            let bytes = fs::read(&tmp).map_err(|e| e.to_string());
            let _ = fs::remove_file(&tmp);
            ws.write_bytes_atomic(path.clone(), bytes?)?;
            if let Some(version) = ws.file_version(path.clone())? {
                write_remote_source_meta(dir, &path, &version)?;
            }
            archive::write_source_version(dir, archive::payload_version(&payload))?;
        }
    }
    if let Some(out) = bundle.filter(|b| b.ends_with("out.bundle")) {
        let _ = fs::remove_file(out);
    }
    let _ = fs::remove_file(dir.join("draft.json"));
    if let Some(turn) = turn {
        turn.announce();
    }
    Ok(Saved { status: history::status(&repo), version: version_now(&path, remote).unwrap_or_default(), conflict: false, kept: false })
}

#[tauri::command]
pub async fn note_checkpoint(token: String, payload: Payload, message: String) -> Result<Status, String> {
    blocking(move || {
        let dir = stage(&token)?;
        let repo = dir.join("repo");
        checkpoint_history(&dir, &payload, &message)?;
        Ok(history::status(&repo))
    })
    .await
}

/// Removes staged attachments that were discarded before being inserted into the note.
#[tauri::command]
pub async fn note_discard_staged(token: String, names: Vec<String>) -> Result<(), String> {
    blocking(move || {
        let assets = stage(&token)?.join("assets");
        for name in names {
            if archive::is_plain_name(&name) {
                let _ = fs::remove_file(assets.join(name));
            }
        }
        Ok(())
    })
    .await
}

/// Removes the cached remote archive and its path/version metadata after a cancelled inspect.
#[tauri::command]
pub async fn note_discard_cached(token: String) -> Result<(), String> {
    blocking(move || {
        discard_remote_cache(&stage(&token)?);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn note_history(token: String) -> Result<Status, String> {
    blocking(move || {
        let dir = stage(&token)?;
        history_status(&dir)
    })
    .await
}

#[tauri::command]
pub async fn note_jump(token: String, hash: String) -> Result<Contents, String> {
    blocking(move || {
        let dir = stage(&token)?;
        history_jump(&dir, &hash)
    })
    .await
}

#[tauri::command]
pub async fn note_close(token: String) -> Result<(), String> {
    blocking(move || {
        let dir = stage(&token)?;
        history::forget(&dir.join("repo"));
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        }
        Ok(())
    })
    .await
}

/// Removes staging folders of panels that no longer exist (called once the layout is restored).
#[tauri::command]
pub async fn note_gc(live: Vec<String>) -> Result<usize, String> {
    blocking(move || Ok(capy_note::remove_orphans(&root(), &live))).await
}

/// Writes `prompt.md` plus its images to `/tmp/capy-prompts/<slug>-<stamp>/` on the machine of
/// the space, where its agents can read them. The markdown uses `{{ASSETS}}/` as the image
/// prefix, replaced by the absolute assets folder.
fn copy_export_assets(staged: &Path, assets: &[&PayloadAsset], out: &Path) -> Result<(), String> {
    for asset in assets {
        fs::copy(staged.join(&asset.staged_name), out.join(&asset.export_name))
            .map_err(|e| format!("no se puede copiar {}: {e}", asset.export_name))?;
    }
    Ok(())
}

fn read_export_assets(staged: &Path, assets: &[&PayloadAsset], markdown_bytes: u64) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut total = markdown_bytes;
    for asset in assets {
        let path = staged.join(&asset.staged_name);
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("no se puede leer {}: {e}", asset.export_name))?;
        if !meta.file_type().is_file() {
            return Err(format!("{} no es un archivo regular", asset.export_name));
        }
        total = total.saturating_add(meta.len());
    }
    if total > capy_rpc::MAX_RPC_BYTES as u64 {
        return Err(format!("los adjuntos de la exportación son demasiado grandes ({} MB)", total / (1024 * 1024)));
    }
    archive::ensure_free_memory(total)?;
    let mut bytes = Vec::with_capacity(assets.len());
    for asset in assets {
        let data = archive::read_file_checked(&staged.join(&asset.staged_name), None)
            .map_err(|e| format!("no se puede leer {}: {e}", asset.export_name))?;
        bytes.push((asset.export_name.clone(), data));
    }
    Ok(bytes)
}

#[tauri::command]
pub async fn note_export_prompt(
    token: String,
    slug: String,
    markdown: String,
    assets: Vec<PayloadAsset>,
    host: Option<String>,
    ws: State<'_, Workspaces>,
) -> Result<Exported, String> {
    let local = ws.local();
    let remote = host.as_deref().filter(|h| !h.is_empty()).map(|h| ws.get(Some(h))).transpose()?;
    blocking(move || {
        let staged = stage(&token)?.join("assets");
        let assets: Vec<&PayloadAsset> =
            assets.iter().filter(|a| is_plain_name(&a.staged_name) && is_plain_name(&a.export_name)).collect();
        match remote {
            // Local media is copied file to file, never loaded whole.
            None => local.export_prompt_with(&slug, &markdown, |out| copy_export_assets(&staged, &assets, out)),
            Some(ws) => {
                let bytes = read_export_assets(&staged, &assets, markdown.len() as u64)?;
                ws.export_prompt(slug, markdown, bytes)
            }
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use capy_core::files::{Hash, Version};
    use capy_rpc::local::LocalWorkspace;

    fn test_payload() -> Payload {
        Payload {
            markdown: "nuevo\n".into(),
            doc_json: r#"{"version":3,"blocks":[]}"#.into(),
            meta: "{}".into(),
            title: "N".into(),
            assets: vec![],
            ..Default::default()
        }
    }

    fn fixture_path(case: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../crates/capy-note/tests/fixtures/{case}/expected.capynote"))
    }

    fn payload_from_contents(contents: &Contents) -> Payload {
        Payload {
            markdown: contents.markdown.clone(),
            doc_json: contents.doc_json.clone().unwrap_or_default(),
            meta: contents.meta.clone(),
            title: contents.title.clone(),
            assets: contents
                .assets
                .iter()
                .map(|asset| PayloadAsset { staged_name: asset.staged_name.clone(), export_name: asset.asset_name.clone() })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn open_and_save_a_fixture_through_the_command_helpers() {
        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
        let root = std::env::temp_dir().join(format!("capy-note-smoke-open-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let note_path = root.join("note.capynote");
        fs::copy(fixture_path("v3-images"), &note_path).unwrap();
        let path = note_path.to_string_lossy().into_owned();
        let stage_dir = root.join("stage");
        let info = inspect_note(&stage_dir, path.clone(), None).unwrap();
        assert!(info.entries >= 3);

        let opened = open_note(&stage_dir, path.clone(), None).unwrap();
        let contents = opened.contents.as_ref().unwrap();
        assert_eq!(contents.title, "Con dos imágenes");
        assert_eq!(contents.assets.len(), 2);
        let payload = payload_from_contents(contents);
        let status = save_note(&stage_dir, path.clone(), payload, None, None).unwrap().status;
        assert!(status.current.is_some());

        let stage_after = root.join("stage-after");
        let reopened = open_note(&stage_after, path.clone(), None).unwrap();
        let saved = reopened.contents.as_ref().unwrap();
        assert_eq!(saved.markdown, contents.markdown);
        assert_eq!(saved.doc_json, contents.doc_json);
        assert_eq!(saved.assets.len(), 2);
        for (before, after) in contents.assets.iter().zip(&saved.assets) {
            assert_eq!(fs::read(stage_dir.join("assets").join(&before.staged_name)).unwrap(), fs::read(stage_after.join("assets").join(&after.staged_name)).unwrap());
        }
        capy_note::history::forget(&stage_dir.join("repo"));
        capy_note::history::forget(&stage_after.join("repo"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_save_does_not_replace_what_another_program_wrote() {
        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
        let dir = std::env::temp_dir().join(format!("capy-note-conflict-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (stage_dir, path) = (dir.join("stage"), dir.join("a.carpi").to_string_lossy().into_owned());
        fs::create_dir_all(stage_dir.join("assets")).unwrap();
        fs::create_dir_all(stage_dir.join("repo")).unwrap();
        let first = save_note(&stage_dir, path.clone(), test_payload(), None, None).unwrap();
        let other = fs::read(&path).unwrap().into_iter().chain(*b"more").collect::<Vec<u8>>();
        fs::write(&path, &other).unwrap();
        let refused = save_note(&stage_dir, path.clone(), test_payload(), None, first.version.as_deref()).unwrap();
        assert!(refused.conflict && refused.version != first.version);
        assert_eq!(fs::read(&path).unwrap(), other);
        let saved = save_note(&stage_dir, path.clone(), test_payload(), None, refused.version.as_deref()).unwrap();
        assert!(!saved.conflict && fs::read(&path).unwrap() != other);
        fs::remove_file(&path).unwrap();
        assert!(!save_note(&stage_dir, path.clone(), test_payload(), None, saved.version.as_deref()).unwrap().conflict, "one that is gone is written again");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn checkpoint_export_and_reimport_history_through_the_command_helpers() {
        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
        let root = std::env::temp_dir().join(format!("capy-note-smoke-history-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let note_path = root.join("note.capynote");
        fs::copy(fixture_path("v3-history"), &note_path).unwrap();
        let path = note_path.to_string_lossy().into_owned();
        let stage_dir = root.join("stage");
        let opened = open_note(&stage_dir, path.clone(), None).unwrap();
        let contents = opened.contents.as_ref().unwrap();
        assert!(contents.has_history);
        let repo = stage_dir.join("repo");
        assert_eq!(capy_note::history::status(&repo).total, 2);

        let mut payload = payload_from_contents(contents);
        payload.markdown = "actualizado\n".into();
        checkpoint_history(&stage_dir, &payload, "Editar").unwrap();
        assert_eq!(capy_note::history::status(&repo).total, 3);
        let exported = root.join("exported.bundle");
        assert!(capy_note::history::export(&repo, &exported).unwrap());
        let restored_stage = root.join("restored");
        fs::create_dir_all(&restored_stage).unwrap();
        let restored_repo = restored_stage.join("repo");
        capy_note::history::restore(&restored_repo, &exported).unwrap();
        assert_eq!(capy_note::history::status(&restored_repo).total, 3);

        save_note(&stage_dir, path.clone(), payload, None, None).unwrap();
        let reopened_stage = root.join("reopened");
        let reopened = open_note(&reopened_stage, path, None).unwrap();
        assert!(reopened.contents.as_ref().unwrap().has_history);
        assert_eq!(capy_note::history::status(&reopened_stage.join("repo")).total, 3);
        capy_note::history::forget(&repo);
        capy_note::history::forget(&restored_repo);
        capy_note::history::forget(&reopened_stage.join("repo"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn save_keeps_original_bundle_when_restore_failed_without_refs() {
        if !capy_note::history::available() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("capy-history-norefs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let original = dir.join("history.bundle");
        fs::write(&original, b"not a git bundle").unwrap();
        let repo = dir.join("repo");
        assert!(capy_note::history::restore(&repo, &original).is_err());
        assert!(capy_note::history::status(&repo).current.is_none());
        let marker = "historial inválido";
        fs::write(dir.join(HISTORY_ERROR_FILE), marker).unwrap();

        let payload = test_payload();
        let bundle = history_bundle_for_save(&dir, &repo, &payload, "Guardar").unwrap();
        assert_eq!(bundle.as_deref(), Some(original.as_path()));
        assert_eq!(fs::read(&original).unwrap(), b"not a git bundle");
        assert_eq!(history_error_marker(&dir).as_deref(), Some(marker));
        checkpoint_history(&dir, &payload, "Edit").unwrap();
        assert!(capy_note::history::status(&repo).current.is_none());
        assert!(history_error_marker(&dir).is_some());
        assert_eq!(history_status(&dir).unwrap_err(), marker);
        assert_eq!(history_jump(&dir, &"a".repeat(40)).unwrap_err(), marker);

        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
        let note_path = dir.join("note.capynote");
        capy_note::archive::pack(&note_path, &dir, &payload, bundle.as_deref()).unwrap();
        let out = dir.join("unpacked");
        capy_note::archive::unpack(&note_path, &out).unwrap();
        assert_eq!(fs::read(out.join("history.bundle")).unwrap(), b"not a git bundle");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage_bytes_accepts_associated_files_and_validates_names() {
        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
        let dir = std::env::temp_dir().join(format!("capy-stage-associated-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let staged = stage_bytes_in(&dir, "diagrama.excalidraw", b"{}").unwrap();
        assert_eq!(staged.size_bytes, 2);
        assert!(staged.staged_name.ends_with("-diagrama.excalidraw"));
        assert_eq!(fs::metadata(dir.join(&staged.staged_name)).unwrap().permissions().mode() & 0o777, 0o644);
        assert!(stage_bytes_in(&dir, "../escape.bin", b"x").is_err());
        assert!(stage_bytes_in(&dir, "vacio.excalidraw", b"").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_and_save_v4_associated_fixture_keeps_associated_files() {
        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
        let root = std::env::temp_dir().join(format!("capy-note-v4-associated-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let note_path = root.join("associated.capynote");
        fs::copy(fixture_path("v4-associated"), &note_path).unwrap();
        let path = note_path.to_string_lossy().into_owned();
        let stage_dir = root.join("stage");
        let opened = open_note(&stage_dir, path.clone(), None).unwrap();
        let contents = opened.contents.as_ref().unwrap();
        assert_eq!(contents.assets.len(), 3);
        assert!(contents.assets.iter().any(|asset| asset.asset_name.ends_with(".excalidraw")));
        let original = stage_dir.join(ORIGINAL_ARCHIVE);
        assert_eq!(fs::read(&original).unwrap(), fs::read(&note_path).unwrap());
        let payload = payload_from_contents(contents);
        save_note(&stage_dir, path.clone(), payload, None, None).unwrap();
        let reopened_stage = root.join("reopened");
        let reopened = open_note(&reopened_stage, path, None).unwrap();
        let saved = reopened.contents.as_ref().unwrap();
        assert_eq!(saved.assets.len(), 3);
        for (before, after) in contents.assets.iter().zip(&saved.assets) {
            assert_eq!(before.asset_name, after.asset_name);
            assert_eq!(fs::read(stage_dir.join("assets").join(&before.staged_name)).unwrap(), fs::read(reopened_stage.join("assets").join(&after.staged_name)).unwrap());
        }
        capy_note::history::forget(&stage_dir.join("repo"));
        capy_note::history::forget(&reopened_stage.join("repo"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn inspect_caches_remote_archive_once_and_open_reuses_it() {
        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
        let root = std::env::temp_dir().join(format!("capy-note-remote-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let note_path = root.join("remote.capynote");
        fs::copy(fixture_path("v3-images"), &note_path).unwrap();
        let path = note_path.to_string_lossy().into_owned();
        let ws = LocalWorkspace::new(std::time::Duration::from_secs(5));
        let stage_dir = root.join("stage");
        let info = inspect_note(&stage_dir, path.clone(), Some(&ws)).unwrap();
        assert!(info.entries >= 3);
        assert!(stage_dir.join(CACHED_REMOTE).is_file());
        let opened = open_note(&stage_dir, path.clone(), Some(&ws)).unwrap();
        assert_eq!(opened.contents.as_ref().unwrap().title, "Con dos imágenes");
        assert!(stage_dir.join(ORIGINAL_ARCHIVE).is_file());
        assert!(!stage_dir.join(CACHED_REMOTE).exists());
        assert_eq!(fs::read(stage_dir.join(ORIGINAL_ARCHIVE)).unwrap(), fs::read(&note_path).unwrap());
        capy_note::history::forget(&stage_dir.join("repo"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn export_asset_copy_copies_archive_image_and_propagates_errors() {
        let dir = std::env::temp_dir().join(format!("capy-note-export-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let staged = dir.join("staged");
        let out = dir.join("out");
        fs::create_dir_all(&staged).unwrap();
        fs::create_dir_all(&out).unwrap();
        fs::write(staged.join("load-2-01-foto.png"), [1u8, 2, 3]).unwrap();
        let asset = PayloadAsset { staged_name: "load-2-01-foto.png".into(), export_name: "01-foto.png".into() };
        copy_export_assets(&staged, &[&asset], &out).unwrap();
        assert_eq!(fs::read(out.join("01-foto.png")).unwrap(), [1u8, 2, 3]);
        let missing = PayloadAsset { staged_name: "missing.png".into(), export_name: "02-missing.png".into() };
        let err = copy_export_assets(&staged, &[&missing], &out).unwrap_err();
        assert!(err.contains("no se puede copiar"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn drafts_are_keyed_per_document_and_clear_their_durable_assets() {
        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
        let root = std::env::temp_dir().join(format!("capy-drafts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let token = "draft-0123456789abcdef";
        assert_eq!(read_draft_at(&root, token).unwrap(), None);
        write_draft_at(&root, token, Some(r#"{"version":2,"docJson":"{}"}"#.into())).unwrap();
        save_draft_asset_at(&root, token, "00000001-foto.png", b"png").unwrap();
        let file = capy_note::draft_file(&root, token).unwrap();
        let asset = capy_note::draft_assets_dir(&root, token).unwrap().join("00000001-foto.png");
        assert!(file.is_file() && asset.is_file());
        assert_eq!(read_draft_at(&root, token).unwrap().as_deref(), Some(r#"{"version":2,"docJson":"{}"}"#));
        assert_eq!(read_draft_asset_at(&root, token, "00000001-foto.png").unwrap(), b"png");
        assert!(save_draft_asset_at(&root, token, "../escape.png", b"x").is_err());
        assert!(read_draft_asset_at(&root, token, "../escape.png").is_err());
        assert!(write_draft_at(&root, "../escape", Some("x".into())).is_err());
        assert!(save_draft_asset_at(&root, "../escape", "a.png", b"x").is_err());

        write_draft_at(&root, token, None).unwrap();
        assert!(!file.exists());
        assert!(!asset.exists());
        assert_eq!(read_draft_at(&root, token).unwrap(), None);
        write_draft_at(&root, "draft-other", Some("{}".into())).unwrap();
        assert!(capy_note::draft_file(&root, "draft-other").unwrap().is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn draft_header_reads_only_path_and_ignores_the_rest() {
        let dir = std::env::temp_dir().join(format!("capy-draft-header-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("draft.json");
        fs::write(&file, r#"{"path":"/notas/a.capynote","doc":{"blocks":[{"type":"paragraph"}]},"savedJson":"{\"x\":1}"}"#).unwrap();
        assert_eq!(draft_path_of(&file).as_deref(), Some("/notas/a.capynote"));
        fs::write(&file, r#"{"doc":{}"#).unwrap();
        assert_eq!(draft_path_of(&file), None);
        fs::write(&file, r#"{"doc":{},"path":123}"#).unwrap();
        assert_eq!(draft_path_of(&file).as_deref(), Some(""));
    }

    #[test]
    fn staged_files_are_0644_even_from_executable_sources() {
        let dir = std::env::temp_dir().join(format!("capy-staged-mode-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.png");
        fs::write(&source, b"img").unwrap();
        fs::set_permissions(&source, fs::Permissions::from_mode(0o755)).unwrap();
        let dest = dir.join("dest.png");
        write_staged_0644(&dest, fs::File::open(&source).unwrap()).unwrap();
        assert_eq!(fs::metadata(&dest).unwrap().permissions().mode() & 0o777, 0o644);
        let from_bytes = dir.join("bytes.png");
        write_staged_0644(&from_bytes, b"img".as_slice()).unwrap();
        assert_eq!(fs::metadata(&from_bytes).unwrap().permissions().mode() & 0o777, 0o644);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_cache_reuse_requires_same_path_and_version() {
        let version = Version { mtime_ms: 1, hash: Hash(2) };
        let meta = serde_json::json!({ "path": "/note.capynote", "version": version });
        assert!(remote_cache_reusable(Some(&meta), "/note.capynote", Some(&version)));
        assert!(!remote_cache_reusable(Some(&meta), "/other.capynote", Some(&version)));
        assert!(!remote_cache_reusable(Some(&meta), "/note.capynote", Some(&Version { mtime_ms: 2, hash: Hash(2) })));
        assert!(!remote_cache_reusable(Some(&meta), "/note.capynote", None));
        assert!(!remote_cache_reusable(None, "/note.capynote", Some(&version)));
    }

    #[test]
    fn draft_files_and_dirs_are_private_and_reject_symlinks() {
        use std::os::unix::fs::symlink;
        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));

        let root = std::env::temp_dir().join(format!("capy-draft-security-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let token = "draft-security";
        write_draft_at(&root, token, Some(r#"{"version":2}"#.into())).unwrap();
        save_draft_asset_at(&root, token, "a.png", b"png").unwrap();

        let drafts = root.join("drafts");
        let assets = capy_note::draft_assets_dir(&root, token).unwrap();
        let file = capy_note::draft_file(&root, token).unwrap();
        let asset = assets.join("a.png");
        assert_eq!(fs::metadata(&drafts).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&assets).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(&asset).unwrap().permissions().mode() & 0o777, 0o600);

        let outside = root.join("outside.txt");
        fs::write(&outside, "secreto").unwrap();
        fs::remove_file(&file).unwrap();
        symlink(&outside, &file).unwrap();
        let err = read_draft_at(&root, token).unwrap_err();
        assert!(err.contains("regular"), "{err}");
        fs::remove_file(&file).unwrap();
        write_draft_at(&root, token, Some("ok".into())).unwrap();
        assert_eq!(read_draft_at(&root, token).unwrap().as_deref(), Some("ok"));

        fs::remove_file(&asset).unwrap();
        symlink(&outside, &asset).unwrap();
        let err = read_draft_asset_at(&root, token, "a.png").unwrap_err();
        assert!(err.contains("regular"), "{err}");

        let other_assets = root.join("other-assets");
        fs::create_dir_all(&other_assets).unwrap();
        fs::write(other_assets.join("keep.png"), b"keep").unwrap();
        let linked_assets = capy_note::draft_assets_dir(&root, "draft-linked").unwrap();
        symlink(&other_assets, &linked_assets).unwrap();
        write_draft_at(&root, "draft-linked", None).unwrap();
        assert!(other_assets.join("keep.png").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn export_assets_are_capped_before_reading() {
        let dir = std::env::temp_dir().join(format!("capy-export-assets-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let staged = dir.join("staged");
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("a.png"), [1u8, 2, 3]).unwrap();
        let asset = PayloadAsset { staged_name: "a.png".into(), export_name: "01-a.png".into() };
        assert_eq!(read_export_assets(&staged, &[&asset], 4).unwrap(), vec![("01-a.png".into(), vec![1, 2, 3])]);

        let err = read_export_assets(&staged, &[&asset], capy_rpc::MAX_RPC_BYTES as u64).unwrap_err();
        assert!(err.contains("grande"), "{err}");

        let huge = PayloadAsset { staged_name: "huge.bin".into(), export_name: "01-huge.bin".into() };
        let handle = fs::File::create(staged.join("huge.bin")).unwrap();
        handle.set_len(capy_rpc::MAX_RPC_BYTES as u64 + 1).unwrap();
        let err = read_export_assets(&staged, &[&huge], 0).unwrap_err();
        assert!(err.contains("grande"), "{err}");

        let missing = PayloadAsset { staged_name: "missing.png".into(), export_name: "02-missing.png".into() };
        let err = read_export_assets(&staged, &[&missing], 0).unwrap_err();
        assert!(err.contains("no se puede leer"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn creating_a_note_never_replaces_an_existing_file() {
        capy_note::archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
        let dir = std::env::temp_dir().join(format!("capy-note-create-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let ws = LocalWorkspace::new(std::time::Duration::from_secs(5));
        let path = dir.join("a.capynote").to_string_lossy().into_owned();
        create_note(&ws, path.clone(), &dir.join("scratch")).unwrap();
        let first = fs::read(&path).unwrap();
        assert!(!first.is_empty());
        fs::write(&path, b"user data").unwrap();
        assert!(create_note(&ws, path.clone(), &dir.join("scratch")).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"user data");
        let _ = fs::remove_dir_all(&dir);
    }
}
