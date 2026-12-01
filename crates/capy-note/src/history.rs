//! Persistent checkpoints (.docs/notes.md): a git repo in the note's staging folder, shipped inside
//! the archive as `history.bundle`. `main` is the current position and `refs/capy/tip` the newest
//! checkpoint, so jumping back keeps the way forward until the next edit.

use crate::archive::{is_plain_name, Asset, Contents, Payload, FORMAT_VERSION};
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const MAX_COMMITS: usize = 80;
const TIP: &str = "refs/capy/tip";
const HERDR_TIP: &str = "refs/herdr/tip";

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub hash: String,
    pub at: u64,
    pub message: String,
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

fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git").arg("-C").arg(repo).args(args).env("GIT_TERMINAL_PROMPT", "0").output().map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn available() -> bool {
    Command::new("git").arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
}

fn init(repo: &Path) -> Result<(), String> {
    if repo.join(".git").is_dir() {
        return Ok(());
    }
    fs::create_dir_all(repo).map_err(|e| e.to_string())?;
    git(repo, &["init", "-q", "-b", "main"])?;
    for (key, value) in [("user.name", "capy notes"), ("user.email", "notes@capy.local"), ("core.autocrlf", "false"), ("gc.auto", "0"), ("commit.gpgsign", "false")] {
        git(repo, &["config", key, value])?;
    }
    Ok(())
}

fn head(repo: &Path) -> Option<String> {
    git(repo, &["rev-parse", "--verify", "-q", "main"]).ok().filter(|h| !h.is_empty())
}

/// Rebuilds the repo from a bundle (ours or Herdr's). Missing or broken bundles leave an empty repo.
pub fn restore(repo: &Path, bundle: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(repo);
    init(repo)?;
    let bundle_arg = bundle.to_string_lossy().to_string();
    let heads = git(repo, &["bundle", "list-heads", &bundle_arg])?;
    let mut specs = vec![];
    for line in heads.lines() {
        let Some((_, name)) = line.split_once(' ') else { continue };
        match name {
            "refs/heads/main" => specs.push("+refs/heads/main:refs/heads/main".to_string()),
            TIP | HERDR_TIP => specs.push(format!("+{name}:{TIP}")),
            _ => {}
        }
    }
    if specs.is_empty() {
        return Ok(());
    }
    let mut args = vec!["fetch", "-q", "--update-head-ok", &bundle_arg];
    args.extend(specs.iter().map(String::as_str));
    git(repo, &args)?;
    if head(repo).is_some() {
        git(repo, &["reset", "-q", "--hard", "main"])?;
        if git(repo, &["rev-parse", "--verify", "-q", TIP]).is_err() {
            git(repo, &["update-ref", TIP, "main"])?;
        }
    }
    Ok(())
}

/// Commits the document if it changed. Returns whether a checkpoint was made.
pub fn checkpoint(repo: &Path, stage: &Path, payload: &Payload, message: &str) -> Result<bool, String> {
    init(repo)?;
    let assets = repo.join("assets");
    let _ = fs::remove_dir_all(&assets);
    fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
    for asset in &payload.assets {
        if is_plain_name(&asset.staged_name) && is_plain_name(&asset.export_name) {
            let _ = fs::copy(stage.join("assets").join(&asset.staged_name), assets.join(&asset.export_name));
        }
    }
    fs::write(repo.join("doc.json"), &payload.doc_json).map_err(|e| e.to_string())?;
    fs::write(repo.join("note.md"), &payload.markdown).map_err(|e| e.to_string())?;
    let meta = json!({ "version": FORMAT_VERSION, "title": payload.title });
    fs::write(repo.join("meta.json"), serde_json::to_string_pretty(&meta).unwrap_or_default()).map_err(|e| e.to_string())?;

    git(repo, &["add", "-A"])?;
    if head(repo).is_some() && git(repo, &["diff", "--cached", "--quiet"]).is_ok() {
        return Ok(false);
    }
    let clean: String = message.chars().filter(|c| !c.is_control()).take(80).collect();
    git(repo, &["commit", "-q", "--no-verify", "-m", if clean.trim().is_empty() { "Edit" } else { clean.trim() }])?;
    git(repo, &["update-ref", TIP, "main"])?;
    trim(repo)?;
    Ok(true)
}

/// Keeps the newest `MAX_COMMITS` checkpoints by replaying them onto a fresh root.
fn trim(repo: &Path) -> Result<(), String> {
    let list = git(repo, &["rev-list", "--reverse", TIP])?;
    let all: Vec<&str> = list.lines().collect();
    if all.len() <= MAX_COMMITS {
        return Ok(());
    }
    let main = head(repo).unwrap_or_default();
    let keep = &all[all.len() - MAX_COMMITS..];
    let mut parent: Option<String> = None;
    let mut new_main = None;
    for hash in keep {
        let info = git(repo, &["log", "-1", "--format=%ct%x1f%s", hash])?;
        let (at, message) = info.split_once('\x1f').unwrap_or(("0", "Edit"));
        let tree = format!("{hash}^{{tree}}");
        let mut args = vec!["commit-tree", tree.as_str(), "-m", message];
        if let Some(p) = parent.as_deref() {
            args.extend(["-p", p]);
        }
        let date = format!("@{at} +0000");
        let out = Command::new("git").arg("-C").arg(repo).args(&args).env("GIT_AUTHOR_DATE", &date).env("GIT_COMMITTER_DATE", &date).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        let rewritten = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if *hash == main {
            new_main = Some(rewritten.clone());
        }
        parent = Some(rewritten);
    }
    let tip = parent.ok_or("historial vacío")?;
    let main_target = new_main.unwrap_or_else(|| git(repo, &["rev-list", "--max-parents=0", &tip]).unwrap_or_else(|_| tip.clone()));
    git(repo, &["update-ref", "refs/heads/main", &main_target])?;
    git(repo, &["update-ref", TIP, &tip])?;
    let _ = git(repo, &["reflog", "expire", "--expire=now", "--all"]);
    let _ = git(repo, &["gc", "-q", "--prune=now"]);
    Ok(())
}

pub fn status(repo: &Path) -> Status {
    let Some(current) = head(repo) else { return Status::default() };
    let undo = git(repo, &["rev-parse", "--verify", "-q", "main~1"]).ok().filter(|h| !h.is_empty());
    let redo = git(repo, &["rev-list", "--reverse", "--ancestry-path", &format!("main..{TIP}")]).ok().and_then(|out| out.lines().next().map(str::to_string));
    let total = git(repo, &["rev-list", "--count", TIP]).ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let commits = git(repo, &["log", &format!("-n{MAX_COMMITS}"), "--format=%H%x1f%ct%x1f%s", TIP])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\x1f');
            Some(Commit { hash: parts.next()?.to_string(), at: parts.next()?.parse::<u64>().ok()? * 1000, message: parts.next().unwrap_or("Edit").to_string() })
        })
        .collect();
    Status { current: Some(current), undo, redo, total, commits }
}

/// Moves `main` to `hash` (one of the tip's ancestors) and returns that checkpoint's document,
/// with its images copied into `stage/assets` under fresh names.
pub fn jump(repo: &Path, stage: &Path, hash: &str) -> Result<Contents, String> {
    if !hash.chars().all(|c| c.is_ascii_hexdigit()) || hash.len() < 7 {
        return Err("checkpoint inválido".into());
    }
    git(repo, &["merge-base", "--is-ancestor", hash, TIP]).map_err(|_| "el checkpoint no está en el historial".to_string())?;
    git(repo, &["reset", "-q", "--hard", hash])?;
    load(repo, stage)
}

fn load(repo: &Path, stage: &Path) -> Result<Contents, String> {
    let stage_assets = stage.join("assets");
    fs::create_dir_all(&stage_assets).map_err(|e| e.to_string())?;
    let mut contents = Contents { meta: json!({}), ..Default::default() };
    let short = head(repo).unwrap_or_default().chars().take(7).collect::<String>();
    if let Ok(entries) = fs::read_dir(repo.join("assets")) {
        let mut names: Vec<String> = entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| is_plain_name(n)).collect();
        names.sort();
        for name in names {
            let staged_name = format!("hist-{short}-{name}");
            let Ok(size) = fs::copy(repo.join("assets").join(&name), stage_assets.join(&staged_name)) else { continue };
            contents.assets.push(Asset { archive_path: format!("assets/{name}"), asset_name: name, staged_name, size_bytes: size });
        }
    }
    contents.doc_json = fs::read(repo.join("doc.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    contents.markdown = fs::read_to_string(repo.join("note.md")).unwrap_or_default();
    contents.meta = fs::read(repo.join("meta.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or_else(|| json!({}));
    contents.title = contents.meta.get("title").and_then(Value::as_str).unwrap_or_default().to_string();
    Ok(contents)
}

/// Writes `main` and the tip into `out`; false when there is nothing to save.
pub fn export(repo: &Path, out: &Path) -> Result<bool, String> {
    if head(repo).is_none() {
        return Ok(false);
    }
    let _ = fs::remove_file(out);
    git(repo, &["bundle", "create", "-q", &out.to_string_lossy(), "main", TIP])?;
    Ok(true)
}
