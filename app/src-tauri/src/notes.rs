//! Tauri side of `.capynote` notes (.docs/notes.md). Each note panel owns a staging folder named
//! after its panel id; images travel by path (`file_bytes`) or raw bodies, never as JSON.

use capy_note::archive::{self, Contents, Payload, PayloadAsset};
use capy_note::history::{self, Status};
use capy_rpc::local::is_plain_name;
use capy_rpc::ops::Exported;
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::State;

use crate::workspace::Workspaces;

fn root() -> PathBuf {
    capy_core::state::state_dir().join("notes")
}

fn stage(token: &str) -> Result<PathBuf, String> {
    capy_note::stage_dir(&root(), token)
}

fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> impl std::future::Future<Output = Result<T, String>> {
    async move { tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())? }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    stage_dir: String,
    contents: Option<Contents>,
    draft: Option<Value>,
    history: bool,
}

/// Creates an empty note, refusing to replace an existing file on either side.
#[tauri::command]
pub async fn note_create(path: String, host: Option<String>, ws: State<'_, Workspaces>) -> Result<String, String> {
    let ws = ws.get(host.as_deref())?;
    blocking(move || create_note(&*ws, path, &root())).await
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
        let draft_path = |d: &Value| d.get("path").and_then(Value::as_str).unwrap_or("").to_string();
        let draft = fs::read(dir.join("draft.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(|d| draft_path(d) == path);
        let history = history::available();
        if draft.is_some() {
            return Ok(Opened { stage_dir: dir.to_string_lossy().into_owned(), contents: None, draft, history });
        }
        if path.is_empty() {
            fs::create_dir_all(dir.join("assets")).map_err(|e| e.to_string())?;
            return Ok(Opened { stage_dir: dir.to_string_lossy().into_owned(), contents: None, draft: None, history });
        }
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // Local archives unpack in place; remote ones are fetched whole first.
        let contents = match remote {
            None => archive::unpack(Path::new(&path), &dir)?,
            Some(ws) => {
                let bytes = ws.file_bytes(path.clone())?;
                let tmp = dir.join(".remote.capynote");
                fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
                let res = archive::unpack(&tmp, &dir);
                let _ = fs::remove_file(&tmp);
                res?
            }
        };
        if contents.has_history && history {
            if let Err(e) = history::restore(&dir.join("repo"), &dir.join("history.bundle")) {
                eprintln!("capy: note history not restored: {e}");
            }
        }
        Ok(Opened { stage_dir: dir.to_string_lossy().into_owned(), contents: Some(contents), draft: None, history })
    })
    .await
}

/// Keeps (or drops, with `null`) the unsaved state so it survives a UI restart.
#[tauri::command]
pub async fn note_draft(token: String, draft: Option<Value>) -> Result<(), String> {
    blocking(move || {
        let file = stage(&token)?.join("draft.json");
        match draft {
            Some(d) => fs::write(&file, serde_json::to_vec(&d).map_err(|e| e.to_string())?).map_err(|e| e.to_string()),
            None => fs::remove_file(&file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) }),
        }
    })
    .await
}

/// The size limit of an accepted image, video or audio file.
fn media_limit(name: &str) -> Result<u64, String> {
    archive::media_limit(name).ok_or_else(|| {
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        format!("formato no soportado: .{ext}")
    })
}

fn too_big(name: &str, limit: u64) -> String {
    format!("{name}: vacío o supera {} MB", limit / 1024 / 1024)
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Staged {
    staged_name: String,
    size_bytes: u64,
}

/// Stages a pasted image, video or audio; the raw body is the file, headers carry `token` and `name`.
#[tauri::command]
pub async fn note_stage_bytes(request: tauri::ipc::Request<'_>) -> Result<Staged, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("se esperaban bytes".into()) };
    let header = |key: &str| request.headers().get(key).and_then(|v| v.to_str().ok()).map(str::to_string).ok_or(format!("falta el encabezado {key}"));
    let (token, name, bytes) = (header("token")?, header("name")?, bytes.clone());
    blocking(move || {
        let limit = media_limit(&name)?;
        if !archive::is_plain_name(&name) {
            return Err("nombre de adjunto inválido".into());
        }
        if bytes.is_empty() || bytes.len() as u64 > limit {
            return Err(too_big(&name, limit));
        }
        let assets = stage(&token)?.join("assets");
        fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
        let staged_name = unique_name(&assets, &name);
        fs::write(assets.join(&staged_name), &bytes).map_err(|e| e.to_string())?;
        Ok(Staged { staged_name, size_bytes: bytes.len() as u64 })
    })
    .await
}

/// Stages a local image, video or audio file (picked or dropped).
#[tauri::command]
pub async fn note_stage_file(token: String, path: String, name: String) -> Result<Staged, String> {
    blocking(move || {
        let limit = media_limit(&path)?;
        if !archive::is_plain_name(&name) {
            return Err("nombre de adjunto inválido".into());
        }
        let size = fs::metadata(&path).map_err(|e| format!("no se puede leer {path}: {e}"))?.len();
        if size == 0 || size > limit {
            return Err(too_big(&name, limit));
        }
        let assets = stage(&token)?.join("assets");
        fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
        let staged_name = unique_name(&assets, &name);
        fs::copy(&path, assets.join(&staged_name)).map_err(|e| e.to_string())?;
        Ok(Staged { staged_name, size_bytes: size })
    })
    .await
}

/// Checkpoints (when git exists) and writes the archive with the history inside (local or remote).
#[tauri::command]
pub async fn note_save(token: String, path: String, payload: Payload, host: Option<String>, ws: State<'_, Workspaces>) -> Result<Status, String> {
    let remote = host.as_deref().filter(|h| !h.is_empty()).map(|h| ws.get(Some(h))).transpose()?;
    blocking(move || {
        let dir = stage(&token)?;
        let repo = dir.join("repo");
        let mut bundle = None;
        if history::available() {
            history::checkpoint(&repo, &dir, &payload, "Guardar")?;
            let out = dir.join("out.bundle");
            if history::export(&repo, &out)? {
                bundle = Some(out);
            }
        } else if dir.join("history.bundle").is_file() {
            bundle = Some(dir.join("history.bundle"));
        }
        match remote {
            None => archive::pack(Path::new(&path), &dir, &payload, bundle.as_deref())?,
            Some(ws) => {
                let tmp = dir.join(".out.capynote");
                archive::pack(&tmp, &dir, &payload, bundle.as_deref())?;
                let bytes = fs::read(&tmp).map_err(|e| e.to_string());
                let _ = fs::remove_file(&tmp);
                ws.write_bytes_atomic(path.clone(), bytes?)?;
            }
        }
        if let Some(out) = bundle.filter(|b| b.ends_with("out.bundle")) {
            let _ = fs::remove_file(out);
        }
        let _ = fs::remove_file(dir.join("draft.json"));
        Ok(history::status(&repo))
    })
    .await
}

#[tauri::command]
pub async fn note_checkpoint(token: String, payload: Payload, message: String) -> Result<Status, String> {
    blocking(move || {
        let dir = stage(&token)?;
        let repo = dir.join("repo");
        if history::available() {
            history::checkpoint(&repo, &dir, &payload, &message)?;
        }
        Ok(history::status(&repo))
    })
    .await
}

#[tauri::command]
pub async fn note_history(token: String) -> Result<Status, String> {
    blocking(move || Ok(history::status(&stage(&token)?.join("repo")))).await
}

#[tauri::command]
pub async fn note_jump(token: String, hash: String) -> Result<Contents, String> {
    blocking(move || {
        let dir = stage(&token)?;
        history::jump(&dir.join("repo"), &dir, &hash)
    })
    .await
}

#[tauri::command]
pub async fn note_close(token: String) -> Result<(), String> {
    blocking(move || {
        let dir = stage(&token)?;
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
#[tauri::command]
pub async fn note_export_prompt(
    token: String,
    slug: String,
    markdown: String,
    assets: Vec<PayloadAsset>,
    host: Option<String>,
    ws: State<'_, Workspaces>,
) -> Result<Exported, String> {
    let local = ws.local.clone();
    let remote = host.as_deref().filter(|h| !h.is_empty()).map(|h| ws.get(Some(h))).transpose()?;
    blocking(move || {
        let staged = stage(&token)?.join("assets");
        let assets: Vec<&PayloadAsset> =
            assets.iter().filter(|a| is_plain_name(&a.staged_name) && is_plain_name(&a.export_name)).collect();
        match remote {
            // Local media is copied file to file, never loaded whole.
            None => local.export_prompt_with(&slug, &markdown, |out| {
                for asset in &assets {
                    let _ = fs::copy(staged.join(&asset.staged_name), out.join(&asset.export_name));
                }
            }),
            Some(ws) => {
                let bytes = assets
                    .iter()
                    .filter_map(|a| Some((a.export_name.clone(), fs::read(staged.join(&a.staged_name)).ok()?)))
                    .collect();
                ws.export_prompt(slug, markdown, bytes)
            }
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use capy_rpc::local::LocalWorkspace;

    #[test]
    fn creating_a_note_never_replaces_an_existing_file() {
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
