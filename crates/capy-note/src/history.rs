//! Persistent checkpoints (.docs/notes.md): a git repo in the note's staging folder, shipped inside
//! the archive as `history.bundle`. `main` is the current position and `refs/capy/tip` the newest
//! checkpoint, so jumping back keeps the way forward until the next edit.

use crate::archive::{self, is_plain_name, Asset, Contents, Payload, FORMAT_VERSION};
use serde::Serialize;
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const MAX_COMMITS: usize = 80;
const TIP: &str = "refs/capy/tip";
const TREE_ENTRY_COST: u64 = 4096 + 128;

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
    for (key, value) in [
        ("user.name", "capy notes"),
        ("user.email", "notes@capy.local"),
        ("core.autocrlf", "false"),
        ("core.symlinks", "false"),
        ("core.fileMode", "false"),
        ("gc.auto", "0"),
        ("commit.gpgsign", "false"),
    ] {
        git(repo, &["config", key, value])?;
    }
    Ok(())
}

fn head(repo: &Path) -> Option<String> {
    git(repo, &["rev-parse", "--verify", "-q", "main"]).ok().filter(|h| !h.is_empty())
}

#[cfg(test)]
pub(crate) fn tree_blob_bytes(listing: &str) -> u64 {
    listing
        .lines()
        .filter_map(|line| {
            let (meta, _) = line.split_once('\t')?;
            let size = meta.split_whitespace().nth(3)?;
            size.parse::<u64>().ok()
        })
        .fold(0u64, u64::saturating_add)
}

#[derive(Default)]
struct TreeUsage {
    entries: u64,
    bytes: u64,
    asset_entries: u64,
    asset_bytes: u64,
    doc_size: Option<u64>,
    meta_size: Option<u64>,
    markdown_size: Option<u64>,
}

impl TreeUsage {
    fn asset_needed(&self) -> u64 {
        self.asset_bytes.saturating_add(self.asset_entries.saturating_mul(4096))
    }
}

struct TreeEntry<'a> {
    mode: &'a str,
    kind: &'a str,
    size: Option<u64>,
    path: &'a [u8],
}

fn tree_line_entry(line: &[u8]) -> Option<TreeEntry<'_>> {
    let tab = line.iter().position(|&byte| byte == b'\t')?;
    let meta = std::str::from_utf8(&line[..tab]).ok()?;
    let mut parts = meta.split_whitespace();
    let mode = parts.next()?;
    let kind = parts.next()?;
    let _hash = parts.next()?;
    let size = match parts.next()? {
        "-" => None,
        size => Some(size.parse::<u64>().ok()?),
    };
    let mut path = &line[tab + 1..];
    while matches!(path.last(), Some(b'\n' | b'\r')) {
        path = &path[..path.len() - 1];
    }
    Some(TreeEntry { mode, kind, size, path })
}

#[derive(Default)]
struct TreeShape {
    note: bool,
    doc: bool,
    meta: bool,
    assets: bool,
}

fn is_regular_blob(entry: &TreeEntry<'_>) -> bool {
    matches!(entry.mode, "100644" | "100755") && entry.kind == "blob" && entry.size.is_some()
}

fn validate_tree_entry(entry: &TreeEntry<'_>, shape: &mut TreeShape) -> Result<(), String> {
    let path = std::str::from_utf8(entry.path).map_err(|_| "historial inválido: ruta no UTF-8".to_string())?;
    match entry.path {
        b"note.md" | b"doc.json" | b"meta.json" => {
            if !is_regular_blob(entry) {
                return Err(format!("historial inválido: {path} no es un archivo regular"));
            }
            match entry.path {
                b"note.md" => shape.note = true,
                b"doc.json" => shape.doc = true,
                _ => shape.meta = true,
            }
        }
        b"assets" => {
            if entry.mode != "040000" || entry.kind != "tree" {
                return Err("historial inválido: assets no es un árbol válido".into());
            }
            if shape.assets {
                return Err("historial inválido: assets duplicado".into());
            }
            shape.assets = true;
        }
        _ if entry.path.starts_with(b"assets/") => {
            if !is_regular_blob(entry) {
                return Err(format!("historial inválido: {path} no es un archivo regular"));
            }
            let name = path.strip_prefix("assets/").unwrap_or("");
            if !is_plain_name(name) {
                return Err(format!("historial inválido: nombre de asset no permitido ({path})"));
            }
        }
        _ => return Err(format!("historial inválido: entrada no permitida ({path})")),
    }
    Ok(())
}

/// Streams `git ls-tree -r -t -l` and aborts as soon as the checkout cannot fit in disk space,
/// inodes, or violates the fixed history tree shape.
fn check_tree_limits(
    repo: &Path,
    rev: &str,
    space: &impl Fn(&Path) -> Result<(u64, u64), String>,
    inodes: &impl Fn(&Path) -> Result<(u64, u64), String>,
) -> Result<TreeUsage, String> {
    let (space_total, space_available) = space(repo)?;
    let (inode_total, inode_available) = inodes(repo)?;
    let space_margin = archive::free_space_margin(space_total);
    let inode_margin = archive::free_inodes_margin(inode_total);
    let enforce_inodes = inode_total != 0;
    archive::check_free_space_against(space_total, space_available, 0)?;
    archive::check_free_inodes_against(inode_total, inode_available, 0)?;
    let mut child = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["-c", "core.quotePath=false", "ls-tree", "-r", "-t", "-l", rev])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git ls-tree: {e}"))?;
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("git ls-tree no produjo salida".into());
    };
    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();
    let mut usage = TreeUsage::default();
    let mut shape = TreeShape::default();
    let outcome = loop {
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => break Ok(()),
            Ok(_) => {
                usage.entries = usage.entries.saturating_add(1);
                let Some(entry) = tree_line_entry(&line) else {
                    break Err("historial inválido: línea de árbol inesperada".into());
                };
                if let Err(error) = validate_tree_entry(&entry, &mut shape) {
                    break Err(error);
                }
                if let Some(size) = entry.size {
                    usage.bytes = usage.bytes.saturating_add(size);
                    if entry.path.starts_with(b"assets/") {
                        usage.asset_entries = usage.asset_entries.saturating_add(1);
                        usage.asset_bytes = usage.asset_bytes.saturating_add(size);
                    }
                }
                match entry.path {
                    b"doc.json" => usage.doc_size = entry.size,
                    b"meta.json" => usage.meta_size = entry.size,
                    b"note.md" => usage.markdown_size = entry.size,
                    _ => {}
                }
                let needed = usage.bytes.saturating_add(usage.entries.saturating_mul(TREE_ENTRY_COST));
                if enforce_inodes && usage.entries.saturating_add(inode_margin) > inode_available {
                    let error = archive::check_free_inodes_against(inode_total, inode_available, usage.entries)
                        .err()
                        .unwrap_or_else(|| "no hay inodos libres suficientes".into());
                    break Err(error);
                }
                if needed.saturating_add(space_margin) > space_available {
                    let error = archive::check_free_space_against(space_total, space_available, needed)
                        .err()
                        .unwrap_or_else(|| "no hay espacio libre suficiente".into());
                    break Err(error);
                }
                line.clear();
            }
            Err(error) => break Err(format!("git ls-tree: {error}")),
        }
    };
    drop(reader);
    match outcome {
        Ok(()) if !(shape.note && shape.doc && shape.meta) => {
            let _ = child.kill();
            let _ = child.wait();
            Err("historial inválido: faltan archivos de la nota".into())
        }
        Ok(()) => {
            let output = child.wait_with_output().map_err(|e| format!("git ls-tree: {e}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(format!("git ls-tree: {}", stderr.trim()));
            }
            Ok(usage)
        }
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(error)
        }
    }
}

fn configure_checkout(repo: &Path) -> Result<(), String> {
    git(repo, &["config", "core.symlinks", "false"])?;
    let git_dir = PathBuf::from(git(repo, &["rev-parse", "--absolute-git-dir"])?);
    fs::create_dir_all(git_dir.join("info")).map_err(|e| e.to_string())?;
    fs::write(git_dir.join("info/attributes"), "* -text -ident -filter -diff -working-tree-encoding -eol\n")
        .map_err(|e| e.to_string())?;
    let empty = git_dir.join("capy-attributes-empty");
    fs::write(&empty, b"").map_err(|e| e.to_string())?;
    git(repo, &["config", "core.attributesFile", &empty.to_string_lossy()])?;
    Ok(())
}

fn scan_git_blob(repo: &Path, rev: &str, name: &str, size: u64) -> Result<archive::JsonStats, String> {
    let spec = format!("{rev}:{name}");
    let mut child = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["cat-file", "blob", &spec])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git cat-file: {e}"))?;
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("git cat-file no produjo salida".into());
    };
    let mut reader = BufReader::new(stdout);
    let stats = archive::scan_json_stream(&mut reader, size, name);
    drop(reader);
    let output = child.wait_with_output().map_err(|e| format!("git cat-file: {e}"))?;
    if !output.status.success() {
        return Err(format!("git cat-file: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    stats
}

fn git_memory_needed(repo: &Path, rev: &str, usage: &TreeUsage) -> Result<u64, String> {
    let doc_stats = match usage.doc_size {
        Some(size) if size > 0 => scan_git_blob(repo, rev, "doc.json", size)
            .unwrap_or_else(|_| archive::conservative_json_stats(size)),
        _ => archive::JsonStats::default(),
    };
    let meta_stats = match usage.meta_size {
        Some(size) if size > 0 => scan_git_blob(repo, rev, "meta.json", size)
            .unwrap_or_else(|_| archive::conservative_json_stats(size)),
        _ => archive::JsonStats::default(),
    };
    let markdown_bytes = usage.markdown_size.unwrap_or(0);
    Ok(archive::estimated_doc_memory(&doc_stats, markdown_bytes)
        .saturating_add(archive::estimated_json_memory(&meta_stats)))
}

/// Rebuilds the repo from a bundle. Missing or broken bundles leave an empty repo.
pub fn restore(repo: &Path, bundle: &Path) -> Result<(), String> {
    restore_with_limits(repo, bundle, archive::space_stats, archive::inode_stats)
}

pub(crate) fn restore_with_limits(
    repo: &Path,
    bundle: &Path,
    space: impl Fn(&Path) -> Result<(u64, u64), String>,
    inodes: impl Fn(&Path) -> Result<(u64, u64), String>,
) -> Result<(), String> {
    let _ = fs::remove_dir_all(repo);
    init(repo)?;
    let bundle_arg = bundle.to_string_lossy().to_string();
    let heads = git(repo, &["bundle", "list-heads", &bundle_arg])?;
    let mut specs = vec![];
    for line in heads.lines() {
        let Some((_, name)) = line.split_once(' ') else { continue };
        match name {
            "refs/heads/main" => specs.push("+refs/heads/main:refs/heads/main".to_string()),
            TIP => specs.push(format!("+{name}:{TIP}")),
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
        let _ = check_tree_limits(repo, "main", &space, &inodes)?;
        configure_checkout(repo)?;
        git(repo, &["reset", "-q", "--hard", "main"])?;
        if git(repo, &["rev-parse", "--verify", "-q", TIP]).is_err() {
            git(repo, &["update-ref", TIP, "main"])?;
        }
    }
    Ok(())
}

fn write_reader_0644(dest: &Path, mut reader: impl Read) -> Result<u64, String> {
    let mut out = fs::File::create(dest).map_err(|e| e.to_string())?;
    let copied = std::io::copy(&mut reader, &mut out).map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    fs::set_permissions(dest, fs::Permissions::from_mode(0o644)).map_err(|e| e.to_string())?;
    Ok(copied)
}

fn write_file_0644(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_reader_0644(path, bytes).map(|_| ())
}

/// Commits the document if it changed. Returns whether a checkpoint was made.
pub fn checkpoint(repo: &Path, stage: &Path, payload: &Payload, message: &str) -> Result<bool, String> {
    archive::ensure_source_writable(stage)?;
    archive::ensure_writable(payload)?;
    let payload_assets = archive::unique_payload_assets(payload)?;
    let mut needed = (payload.markdown.len() + payload.doc_json.len() + 1024) as u64;
    needed = needed.saturating_add(archive::staged_assets_bytes(stage, &payload_assets));
    archive::ensure_free_space(stage, needed)?;
    init(repo)?;
    let assets = repo.join("assets");
    let _ = fs::remove_dir_all(&assets);
    fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
    for asset in &payload_assets {
        if let Ok(input) = fs::File::open(stage.join("assets").join(&asset.staged_name)) {
            let _ = write_reader_0644(&assets.join(&asset.export_name), input);
        }
    }
    write_file_0644(&repo.join("doc.json"), payload.doc_json.as_bytes())?;
    write_file_0644(&repo.join("note.md"), payload.markdown.as_bytes())?;
    let meta = json!({ "version": FORMAT_VERSION, "title": payload.title });
    write_file_0644(&repo.join("meta.json"), serde_json::to_string_pretty(&meta).unwrap_or_default().as_bytes())?;

    git(repo, &["config", "core.fileMode", "false"])?;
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
    jump_with_limits(repo, stage, hash, archive::space_stats, archive::inode_stats, archive::default_open_memory)
}

pub(crate) fn jump_with_limits(
    repo: &Path,
    stage: &Path,
    hash: &str,
    space: impl Fn(&Path) -> Result<(u64, u64), String>,
    inodes: impl Fn(&Path) -> Result<(u64, u64), String>,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<Contents, String> {
    if !hash.chars().all(|c| c.is_ascii_hexdigit()) || hash.len() < 7 {
        return Err("checkpoint inválido".into());
    }
    git(repo, &["merge-base", "--is-ancestor", hash, TIP]).map_err(|_| "el checkpoint no está en el historial".to_string())?;
    let usage = check_tree_limits(repo, hash, &space, &inodes)?;
    let (stage_total, stage_available) = space(stage)?;
    archive::check_free_space_against(stage_total, stage_available, usage.asset_needed())?;
    let needed = git_memory_needed(repo, hash, &usage)?;
    archive::ensure_free_memory_with(needed, memory)?;
    configure_checkout(repo)?;
    let previous = head(repo).ok_or_else(|| "el historial no tiene main".to_string())?;
    if let Err(error) = git(repo, &["reset", "-q", "--hard", hash]) {
        let _ = git(repo, &["reset", "-q", "--hard", &previous]);
        return Err(error);
    }
    match load_contents(repo, stage) {
        Ok(contents) => Ok(contents),
        Err(error) => {
            let _ = git(repo, &["reset", "-q", "--hard", &previous]);
            Err(error)
        }
    }
}

fn open_regular(path: &Path) -> Option<(fs::File, u64)> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let file = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    Some((file, meta.len()))
}

fn read_regular_text(path: &Path) -> Option<String> {
    let (file, len) = open_regular(path)?;
    let mut limited = file.take(len);
    let mut text = String::new();
    limited.read_to_string(&mut text).ok()?;
    Some(text)
}

#[cfg(test)]
fn load_memory_needed(repo: &Path) -> u64 {
    let doc_path = repo.join("doc.json");
    let meta_path = repo.join("meta.json");
    let markdown_path = repo.join("note.md");
    let regular_len = |path: &Path| {
        fs::symlink_metadata(path)
            .ok()
            .filter(|metadata| metadata.file_type().is_file())
            .map(|metadata| metadata.len())
            .unwrap_or(0)
    };
    let json_stats = |path: &Path, name: &str| {
        let len = regular_len(path);
        if len == 0 {
            archive::JsonStats::default()
        } else {
            archive::scan_json_file(path, name).unwrap_or_else(|_| archive::conservative_json_stats(len))
        }
    };
    let markdown_bytes = regular_len(&markdown_path);
    archive::estimated_doc_memory(&json_stats(&doc_path, "doc.json"), markdown_bytes)
        .saturating_add(archive::estimated_json_memory(&json_stats(&meta_path, "meta.json")))
}

#[cfg(test)]
pub(crate) fn load_with_memory(
    repo: &Path,
    stage: &Path,
    memory: impl FnOnce() -> Result<(u64, u64), String>,
) -> Result<Contents, String> {
    let needed = load_memory_needed(repo);
    archive::ensure_free_memory_with(needed, memory)?;
    load_contents(repo, stage)
}

fn load_contents(repo: &Path, stage: &Path) -> Result<Contents, String> {
    let doc_path = repo.join("doc.json");
    let meta_path = repo.join("meta.json");
    let markdown_path = repo.join("note.md");
    let repo_assets = repo.join("assets");
    let mut names: Vec<String> = if let Ok(entries) = fs::read_dir(&repo_assets) {
        entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| is_plain_name(n)).collect()
    } else {
        Vec::new()
    };
    names.sort();
    let mut assets_bytes = 0u64;
    for name in &names {
        if let Some((_, len)) = open_regular(&repo_assets.join(name)) {
            assets_bytes = assets_bytes.saturating_add(len);
        }
    }
    archive::ensure_free_space(stage, assets_bytes.saturating_add((names.len() as u64).saturating_mul(4096)))?;

    let stage_assets = stage.join("assets");
    fs::create_dir_all(&stage_assets).map_err(|e| e.to_string())?;
    let mut contents = Contents::default();
    let short = head(repo).unwrap_or_default().chars().take(7).collect::<String>();
    for name in names {
        let Some((file, len)) = open_regular(&repo_assets.join(&name)) else {
            eprintln!("capy: note history asset skipped (not a regular file): {name}");
            continue;
        };
        let staged_name = format!("hist-{short}-{name}");
        let dest = stage_assets.join(&staged_name);
        let result = {
            let mut limited = file.take(len);
            write_reader_0644(&dest, &mut limited)
        };
        let size = match result {
            Ok(size) => size,
            Err(error) => {
                let _ = fs::remove_file(&dest);
                eprintln!("capy: note history asset skipped ({name}): {error}");
                continue;
            }
        };
        contents.assets.push(Asset { archive_path: format!("assets/{name}"), asset_name: name, staged_name, size_bytes: size });
    }
    let mut doc_header = None;
    if let Some(text) = read_regular_text(&doc_path) {
        if let Some(header) = archive::JsonHeader::parse(&text) {
            doc_header = Some(header);
            contents.doc_json = Some(text);
        }
    }
    contents.markdown = read_regular_text(&markdown_path).unwrap_or_default();
    let meta_text = read_regular_text(&meta_path).unwrap_or_else(|| "{}".into());
    let meta_header = archive::JsonHeader::parse(&meta_text);
    if meta_header.is_some() {
        contents.meta = meta_text;
    }
    contents.source_version = meta_header
        .as_ref()
        .map(|header| header.version)
        .unwrap_or(FORMAT_VERSION)
        .max(doc_header.as_ref().map(|header| header.version).unwrap_or(FORMAT_VERSION));
    contents.title = meta_header.map(|header| header.title).unwrap_or_default();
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
