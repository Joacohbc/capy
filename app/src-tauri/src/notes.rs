//! Tauri side of `.capynote` notes (.docs/notes.md). Each note panel owns a staging folder named
//! after its panel id; images travel by path (`file_bytes`) or raw bodies, never as JSON.

use capy_note::archive::{self, Contents, Payload, PayloadAsset};
use capy_note::history::{self, Status};
use capy_rpc::{RpcRequest, RpcResponse};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

use crate::remote::RemotePool;

const PROMPT_ROOT: &str = "/tmp/capy-prompts";
const MAX_PROMPT_EXPORTS: usize = 20;
const PROMPT_MAX_AGE_SECS: u64 = 24 * 60 * 60;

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

#[tauri::command]
pub async fn note_create(
    path: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<String, String> {
    let remotes = remotes.inner().clone();
    blocking(move || match host.as_deref().filter(|h| !h.is_empty()) {
        None => archive::create(Path::new(&path), &root()).map(|p| p.to_string_lossy().into_owned()),
        Some(h) => {
            let tmp = root().join(format!(".new-{}.capynote", std::process::id()));
            let _ = fs::remove_file(&tmp);
            archive::create(&tmp, &root())?;
            let bytes = fs::read(&tmp).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp);
            match remotes
                .worker(h)?
                .request(|req| RpcRequest::WriteBytesAtomic { req, path: path.clone(), bytes })?
            {
                RpcResponse::Unit { .. } => Ok(path),
                other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
            }
        }
    })
    .await
}

/// Opens `path` into the panel's local staging folder (downloading remote archives via `capy-rpc`),
/// or returns the unsaved draft left there.
#[tauri::command]
pub async fn note_open(
    token: String,
    path: String,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Opened, String> {
    let remotes = remotes.inner().clone();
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
        let contents = match host.as_deref().filter(|h| !h.is_empty()) {
            None => archive::unpack(Path::new(&path), &dir)?,
            Some(h) => {
                let bytes = match remotes.worker(h)?.request(|req| RpcRequest::FileBytes { req, path: path.clone() })? {
                    RpcResponse::FileBytes { bytes, .. } => bytes,
                    other => return Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
                };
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
pub async fn note_save(
    token: String,
    path: String,
    payload: Payload,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Status, String> {
    let remotes = remotes.inner().clone();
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
        match host.as_deref().filter(|h| !h.is_empty()) {
            None => archive::pack(Path::new(&path), &dir, &payload, bundle.as_deref())?,
            Some(h) => {
                let tmp = dir.join(".out.capynote");
                archive::pack(&tmp, &dir, &payload, bundle.as_deref())?;
                let bytes = fs::read(&tmp).map_err(|e| e.to_string())?;
                let _ = fs::remove_file(&tmp);
                match remotes
                    .worker(h)?
                    .request(|req| RpcRequest::WriteBytesAtomic { req, path: path.clone(), bytes })?
                {
                    RpcResponse::Unit { .. } => {}
                    other => return Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
                }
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

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    dir: String,
    md_path: String,
    markdown: String,
}

fn prune_prompts(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else { return };
    let now = std::time::SystemTime::now();
    let mut dirs: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    dirs.retain(|(at, path)| {
        let old = now.duration_since(*at).map(|d| d.as_secs() > PROMPT_MAX_AGE_SECS).unwrap_or(false);
        if old {
            let _ = fs::remove_dir_all(path);
        }
        !old
    });
    dirs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in dirs.iter().skip(MAX_PROMPT_EXPORTS - 1) {
        let _ = fs::remove_dir_all(path);
    }
}

/// Writes `prompt.md` plus its images to `/tmp/capy-prompts/<slug>-<stamp>/`. The markdown uses
/// `{{ASSETS}}/` as the image prefix, replaced here by the absolute assets folder.
#[tauri::command]
pub async fn note_export_prompt(
    token: String,
    slug: String,
    markdown: String,
    assets: Vec<PayloadAsset>,
    host: Option<String>,
    remotes: State<'_, Arc<RemotePool>>,
) -> Result<Exported, String> {
    let remotes = remotes.inner().clone();
    blocking(move || {
        let staged = stage(&token)?.join("assets");
        if let Some(h) = host.as_deref().filter(|h| !h.is_empty()) {
            let mut raw_assets = Vec::new();
            for asset in &assets {
                if archive::is_plain_name(&asset.staged_name) && archive::is_plain_name(&asset.export_name) {
                    if let Ok(bytes) = fs::read(staged.join(&asset.staged_name)) {
                        raw_assets.push((asset.export_name.clone(), bytes));
                    }
                }
            }
            return match remotes.worker(h)?.request(|req| RpcRequest::ExportPrompt {
                req,
                slug,
                markdown,
                assets: raw_assets,
            })? {
                RpcResponse::Json { json, .. } => serde_json::from_str(&json).map_err(|e| e.to_string()),
                other => Err(format!("respuesta inesperada del servidor remoto: {other:?}")),
            };
        }
        let slug: String = slug.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(48).collect();
        let root = Path::new(PROMPT_ROOT);
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(root, fs::Permissions::from_mode(0o700));
        prune_prompts(root);
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let dir = root.join(format!("{}-{secs}", if slug.is_empty() { "note" } else { &slug }));
        let out_assets = dir.join("assets");
        fs::create_dir_all(&out_assets).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        for asset in &assets {
            if archive::is_plain_name(&asset.staged_name) && archive::is_plain_name(&asset.export_name) {
                let _ = fs::copy(staged.join(&asset.staged_name), out_assets.join(&asset.export_name));
            }
        }
        let markdown = markdown.replace("{{ASSETS}}/", &format!("{}/", out_assets.display()));
        let md_path = dir.join("prompt.md");
        fs::write(&md_path, &markdown).map_err(|e| e.to_string())?;
        Ok(Exported { dir: dir.to_string_lossy().into_owned(), md_path: md_path.to_string_lossy().into_owned(), markdown })
    })
    .await
}
