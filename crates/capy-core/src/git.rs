//! Git through the user's `git` CLI, so config, hooks and credentials behave exactly as in a shell.
//! Paths always go after `--` as separate arguments; nothing is interpolated into a shell.

use std::collections::{HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

const MAX_SHOW_BYTES: usize = 20 * 1024 * 1024;

fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(root).env("GIT_TERMINAL_PROMPT", "0").env("GIT_OPTIONAL_LOCKS", "0").stdin(Stdio::null());
    cmd
}

fn run(mut cmd: Command) -> Result<Output, String> {
    let out = cmd.output().map_err(|e| format!("no se pudo ejecutar git: {e}"))?;
    if out.status.success() {
        return Ok(out);
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Err(if stderr.is_empty() { stdout } else { stderr })
}

fn run_with_input(mut cmd: Command, input: &[u8]) -> Result<Output, String> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("no se pudo ejecutar git: {e}"))?;
    child.stdin.take().expect("piped stdin").write_all(input).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(out);
    }
    Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
}

fn text(out: Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Top-level folder of the repository containing `dir`, or `None` outside a repository.
pub fn repo_root(dir: &Path) -> Option<PathBuf> {
    let out = run({
        let mut c = git(dir);
        c.args(["rev-parse", "--show-toplevel"]);
        c
    })
    .ok()?;
    Some(PathBuf::from(text(out).trim_end()))
}

pub const MAX_WATCHED_DIRS: usize = 1024;
pub const DEFAULT_SCAN_DEPTH: u32 = 3;
pub const MAX_SCAN_DEPTH: u32 = 8;
pub const MAX_DISCOVERED_REPOS: usize = 64;
const MAX_SCAN_DIRS: usize = 5000;
const SKIP_SCAN_DIRS: &[&str] = &[".git", ".hg", ".svn", "node_modules", "target", ".venv", "venv", "__pycache__"];

/// Resolves the actual git metadata directory for `root` (follows `.git` files used by worktrees and submodules).
fn resolve_git_dir(root: &Path) -> PathBuf {
    let dot_git = root.join(".git");
    if dot_git.is_file() {
        if let Ok(content) = std::fs::read_to_string(&dot_git) {
            if let Some(raw) = content.lines().next().and_then(|l| l.strip_prefix("gitdir:")) {
                let target = PathBuf::from(raw.trim());
                return if target.is_absolute() { target } else { root.join(target) };
            }
        }
    }
    dot_git
}

/// True when `root` is a linked git worktree (`.git` file pointing into `.git/worktrees/<name>`).
pub fn is_linked_worktree(root: &Path) -> bool {
    let dot_git = root.join(".git");
    if !dot_git.is_file() {
        return false;
    }
    let resolved = resolve_git_dir(root);
    resolved.parent().and_then(|p| p.file_name()).is_some_and(|n| n == "worktrees")
}

/// Directories to watch for status changes: `.git` plus every non-ignored folder, capped.
pub fn watch_dirs(root: &Path) -> Vec<PathBuf> {
    watch_dirs_many(&[root.to_path_buf()])
}

/// Directories to watch across multiple repositories, prioritizing each repo's git metadata dir within `MAX_WATCHED_DIRS`.
pub fn watch_dirs_many(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        if dirs.len() >= MAX_WATCHED_DIRS {
            break;
        }
        let git_dir = resolve_git_dir(root);
        if seen.insert(git_dir.clone()) {
            dirs.push(git_dir);
        }
    }
    for root in roots {
        if dirs.len() >= MAX_WATCHED_DIRS {
            break;
        }
        let walker = ignore::WalkBuilder::new(root).hidden(false).filter_entry(|e| e.file_name() != ".git").build();
        for entry in walker.flatten() {
            if dirs.len() >= MAX_WATCHED_DIRS {
                break;
            }
            if entry.file_type().is_some_and(|t| t.is_dir()) {
                let path = entry.into_path();
                if seen.insert(path.clone()) {
                    dirs.push(path);
                }
            }
        }
    }
    dirs
}

/// Scans subdirectories of `dir` up to `max_depth` levels deep for folders containing `.git` (dir or file).
pub fn discover_repos(dir: &Path, max_depth: u32) -> Result<Vec<String>, String> {
    if !dir.is_dir() {
        return Err("la carpeta no existe".into());
    }
    let limit = max_depth.clamp(1, MAX_SCAN_DEPTH);
    let mut queue = VecDeque::from([(dir.to_path_buf(), 0u32)]);
    let mut visited = 0usize;
    let mut found = Vec::new();

    while let Some((current, depth)) = queue.pop_front() {
        if depth > 0 && current.join(".git").exists() {
            found.push(current.to_string_lossy().into_owned());
            if found.len() >= MAX_DISCOVERED_REPOS {
                break;
            }
        }
        if depth >= limit {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&current) else { continue };
        let mut children = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_str().is_some_and(|n| SKIP_SCAN_DIRS.contains(&n)) {
                continue;
            }
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                children.push(entry.path());
            }
        }
        children.sort();
        for child in children {
            if visited >= MAX_SCAN_DIRS {
                break;
            }
            visited += 1;
            queue.push_back((child, depth + 1));
        }
    }

    found.sort();
    found.dedup();
    Ok(found)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Worktree {
    pub path: String,
    pub branch: Option<String>,
    pub bare: bool,
    pub detached: bool,
    pub main: bool,
}

/// Parses `git worktree list --porcelain`.
pub fn parse_worktrees(raw: &str) -> Vec<Worktree> {
    let mut out = Vec::new();
    let mut current: Option<Worktree> = None;
    for line in raw.lines() {
        if line.is_empty() {
            if let Some(wt) = current.take() {
                out.push(wt);
            }
            continue;
        }
        if let Some(path) = line.strip_prefix("worktree ") {
            if let Some(wt) = current.take() {
                out.push(wt);
            }
            current = Some(Worktree { path: path.to_string(), branch: None, bare: false, detached: false, main: out.is_empty() });
        } else if let Some(wt) = current.as_mut() {
            if let Some(b) = line.strip_prefix("branch ") {
                wt.branch = Some(b.strip_prefix("refs/heads/").unwrap_or(b).to_string());
            } else if line == "bare" {
                wt.bare = true;
            } else if line == "detached" {
                wt.detached = true;
            }
        }
    }
    if let Some(wt) = current {
        out.push(wt);
    }
    out
}

/// Lists all worktrees linked to the repository at `root`.
pub fn worktrees(root: &Path) -> Result<Vec<Worktree>, String> {
    let out = run({
        let mut c = git(root);
        c.args(["worktree", "list", "--porcelain"]);
        c
    })?;
    Ok(parse_worktrees(&text(out)))
}

/// Ignores git's own churn (objects, lock files) so a status refresh does not retrigger itself.
pub fn is_relevant_change(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.ends_with(".lock") {
        return false;
    }
    let in_git = path.components().any(|c| c.as_os_str() == ".git");
    !in_git || matches!(name, "index" | "HEAD" | "ORIG_HEAD" | "MERGE_HEAD" | "FETCH_HEAD")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    /// Source path of a rename or copy.
    pub orig: Option<String>,
    /// Index status (`.` = unchanged), as in `git status --porcelain=v2`.
    pub x: char,
    /// Worktree status.
    pub y: char,
    pub conflict: bool,
    pub untracked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Status {
    pub root: String,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub has_head: bool,
    pub worktree: bool,
    pub entries: Vec<Entry>,
}

fn status_char(xy: &str, i: usize) -> char {
    xy.chars().nth(i).unwrap_or('.')
}

/// Parses `git status --porcelain=v2 -z --branch`.
pub fn parse_status(raw: &str) -> Status {
    let mut status = Status::default();
    let mut fields = raw.split('\0').filter(|f| !f.is_empty());
    while let Some(line) = fields.next() {
        if let Some(header) = line.strip_prefix("# ") {
            let (key, value) = header.split_once(' ').unwrap_or((header, ""));
            match key {
                "branch.oid" => status.has_head = value != "(initial)",
                "branch.head" if value != "(detached)" => status.branch = Some(value.to_string()),
                "branch.upstream" => status.upstream = Some(value.to_string()),
                "branch.ab" => {
                    for part in value.split(' ') {
                        if let Some(n) = part.strip_prefix('+') {
                            status.ahead = n.parse().unwrap_or(0);
                        } else if let Some(n) = part.strip_prefix('-') {
                            status.behind = n.parse().unwrap_or(0);
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        let kind = line.chars().next().unwrap_or(' ');
        match kind {
            '1' | 'u' => {
                let parts: Vec<&str> = line.splitn(if kind == '1' { 9 } else { 11 }, ' ').collect();
                let Some(path) = parts.last() else { continue };
                let xy = parts.get(1).copied().unwrap_or("..");
                status.entries.push(Entry { path: path.to_string(), orig: None, x: status_char(xy, 0), y: status_char(xy, 1), conflict: kind == 'u', untracked: false });
            }
            '2' => {
                let parts: Vec<&str> = line.splitn(10, ' ').collect();
                let Some(path) = parts.last() else { continue };
                let xy = parts.get(1).copied().unwrap_or("..");
                let orig = fields.next().map(str::to_string);
                status.entries.push(Entry { path: path.to_string(), orig, x: status_char(xy, 0), y: status_char(xy, 1), conflict: false, untracked: false });
            }
            '?' => status.entries.push(Entry { path: line[2..].to_string(), orig: None, x: '.', y: '?', conflict: false, untracked: true }),
            _ => {}
        }
    }
    status
}

pub fn status(dir: &Path) -> Result<Option<Status>, String> {
    let Some(root) = repo_root(dir) else { return Ok(None) };
    let out = run({
        let mut c = git(&root);
        c.args(["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all"]);
        c
    })?;
    let mut status = parse_status(&text(out));
    status.root = root.to_string_lossy().into_owned();
    status.worktree = is_linked_worktree(&root);
    Ok(Some(status))
}

fn show(root: &Path, spec: &str) -> Option<String> {
    let out = run({
        let mut c = git(root);
        c.args(["show", "--no-textconv", spec]);
        c
    })
    .ok()?;
    if out.stdout.len() > MAX_SHOW_BYTES {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
}

struct Patch {
    header: String,
    hunks: Vec<(Hunk, String)>,
}

fn parse_range(spec: &str) -> (u32, u32) {
    let (start, len) = spec.split_once(',').unwrap_or((spec, "1"));
    (start.parse().unwrap_or(0), len.parse().unwrap_or(1))
}

fn parse_patch(raw: &str) -> Patch {
    let mut header = String::new();
    let mut hunks: Vec<(Hunk, String)> = Vec::new();
    for line in raw.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix("@@ -") {
            let mut parts = rest.split(' ');
            let (old_start, old_lines) = parse_range(parts.next().unwrap_or("0"));
            let (new_start, new_lines) = parse_range(parts.next().unwrap_or("+0").trim_start_matches('+'));
            hunks.push((Hunk { old_start, old_lines, new_start, new_lines }, line.to_string()));
        } else if let Some((_, body)) = hunks.last_mut() {
            body.push_str(line);
        } else {
            header.push_str(line);
        }
    }
    Patch { header, hunks }
}

fn diff_patch(root: &Path, path: &str, staged: bool) -> Result<Patch, String> {
    let mut c = git(root);
    c.args(["diff", "-U0", "--no-color", "--no-ext-diff", "--no-renames"]);
    if staged {
        c.arg("--cached");
    }
    c.arg("--").arg(path);
    Ok(parse_patch(&text(run(c)?)))
}

pub const MAX_COMPARE_FILES: usize = 2000;
pub const MAX_COMPARE_LOG: u32 = 100;
pub const MAX_DIFF_BATCH: usize = 20;
/// Sentinel ref representing the current working tree (uncommitted + untracked changes).
/// Uses colons so it can never collide with a valid Git branch or tag name.
pub const LOCAL_REF: &str = ":local:";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiffTarget {
    pub path: String,
    pub orig: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diff {
    pub original: String,
    pub modified: String,
    pub hunks: Vec<Hunk>,
    pub binary: bool,
}

fn valid_rev(rev: &str) -> Result<(), String> {
    if rev.is_empty()
        || rev.starts_with('-')
        || rev.contains("..")
        || rev.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(format!("referencia inválida: {rev}"));
    }
    Ok(())
}

/// Both sides of a file as changed by `commit` (parent vs commit).
pub fn commit_diff(root: &Path, commit: &str, path: &str, orig: Option<&str>) -> Result<Diff, String> {
    valid_rev(commit)?;
    let original = show(root, &format!("{commit}^:{}", orig.unwrap_or(path))).unwrap_or_default();
    let modified = show(root, &format!("{commit}:{path}")).unwrap_or_default();
    let binary = original.contains('\0') || modified.contains('\0');
    Ok(Diff { original, modified, hunks: Vec::new(), binary })
}

/// Both sides of a file's change: HEAD vs index when `staged`, index vs worktree otherwise.
pub fn diff(root: &Path, path: &str, orig: Option<&str>, staged: bool) -> Result<Diff, String> {
    let base = orig.unwrap_or(path);
    let (original, modified) = if staged {
        (show(root, &format!("HEAD:{base}")), show(root, &format!(":{path}")))
    } else {
        let index = show(root, &format!(":{path}")).or_else(|| show(root, &format!(":2:{path}")));
        let file = std::fs::read(root.join(path)).ok().filter(|b| b.len() <= MAX_SHOW_BYTES);
        (index, file.map(|b| String::from_utf8_lossy(&b).into_owned()))
    };
    let (original, modified) = (original.unwrap_or_default(), modified.unwrap_or_default());
    let binary = original.contains('\0') || modified.contains('\0');
    let hunks = if binary { Vec::new() } else { diff_patch(root, path, staged)?.hunks.into_iter().map(|(h, _)| h).collect() };
    Ok(Diff { original, modified, hunks, binary })
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HunkAction {
    Stage,
    Unstage,
    Revert,
}

/// Applies one hunk, identified by its ranges so a stale UI never applies the wrong block.
pub fn apply_hunk(root: &Path, path: &str, hunk: Hunk, action: HunkAction) -> Result<(), String> {
    let patch = diff_patch(root, path, action == HunkAction::Unstage)?;
    let Some((_, body)) = patch.hunks.iter().find(|(h, _)| *h == hunk) else {
        return Err("El bloque ya no existe: el archivo cambió. Actualiza el diff.".into());
    };
    let mut c = git(root);
    c.args(["apply", "--unidiff-zero", "--whitespace=nowarn"]);
    match action {
        HunkAction::Stage => c.arg("--cached"),
        HunkAction::Unstage => c.args(["--cached", "-R"]),
        HunkAction::Revert => c.arg("-R"),
    };
    c.arg("-");
    run_with_input(c, format!("{}{}", patch.header, body).as_bytes()).map(|_| ())
}

fn with_paths(root: &Path, args: &[&str], paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut c = git(root);
    c.args(args).arg("--").args(paths);
    run(c).map(|_| ())
}

/// What to do with whole files from the Changes list.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FileAction {
    Stage,
    Unstage,
    Discard,
    Delete,
}

pub fn apply_files(root: &Path, paths: &[String], action: FileAction) -> Result<(), String> {
    match action {
        FileAction::Stage => stage(root, paths),
        FileAction::Unstage => unstage(root, paths),
        FileAction::Discard => discard(root, paths),
        FileAction::Delete => delete_untracked(root, paths),
    }
}

pub fn stage(root: &Path, paths: &[String]) -> Result<(), String> {
    with_paths(root, &["add", "-A"], paths)
}

pub fn unstage(root: &Path, paths: &[String]) -> Result<(), String> {
    let has_head = run({
        let mut c = git(root);
        c.args(["rev-parse", "--verify", "-q", "HEAD"]);
        c
    })
    .is_ok();
    if has_head {
        with_paths(root, &["restore", "--staged"], paths)
    } else {
        with_paths(root, &["rm", "--cached", "-r", "-q"], paths)
    }
}

/// Restores tracked files in the worktree from the index.
pub fn discard(root: &Path, paths: &[String]) -> Result<(), String> {
    with_paths(root, &["restore", "--worktree"], paths)
}

/// Untracked files go to the trash rather than being deleted, so the action can be undone.
pub fn delete_untracked(root: &Path, paths: &[String]) -> Result<(), String> {
    for p in paths {
        let full = root.join(p);
        if !full.starts_with(root) || p.contains("..") {
            return Err(format!("ruta fuera del repositorio: {p}"));
        }
        trash::delete(&full).map_err(|e| format!("{p}: {e}"))?;
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CommitMode {
    /// Stages everything first when nothing is staged (VS Code's smart commit).
    Smart,
    Staged,
    Amend,
}

fn has_staged(root: &Path) -> bool {
    let mut c = git(root);
    c.args(["diff", "--cached", "--quiet"]);
    c.status().map(|s| !s.success()).unwrap_or(false)
}

pub fn commit(root: &Path, message: &str, mode: CommitMode) -> Result<String, String> {
    let message = message.trim();
    if message.is_empty() && mode != CommitMode::Amend {
        return Err("Escribe un mensaje de commit.".into());
    }
    if mode == CommitMode::Smart && !has_staged(root) {
        run({
            let mut c = git(root);
            c.args(["add", "-A"]);
            c
        })?;
    }
    if mode != CommitMode::Amend && !has_staged(root) {
        return Err("No hay cambios para hacer commit.".into());
    }
    let mut c = git(root);
    c.arg("commit");
    if mode == CommitMode::Amend {
        c.arg("--amend");
    }
    if message.is_empty() {
        c.arg("--no-edit");
        run(c)?;
    } else {
        c.args(["-F", "-"]);
        run_with_input(c, message.as_bytes())?;
    }
    let out = run({
        let mut c = git(root);
        c.args(["log", "-1", "--format=%h %s"]);
        c
    })?;
    Ok(text(out).trim().to_string())
}

/// True when HEAD is already on a remote branch, so amending would rewrite published history.
pub fn head_pushed(root: &Path) -> bool {
    run({
        let mut c = git(root);
        c.args(["branch", "-r", "--contains", "HEAD"]);
        c
    })
    .map(|o| !text(o).trim().is_empty())
    .unwrap_or(false)
}

/// Local commits not on any remote branch (`<short hash> <subject>`), newest first, at most `max`.
/// Empty in a repository without remotes: there is nowhere to push them.
pub fn unpushed(root: &Path, max: usize) -> Result<Vec<String>, String> {
    if remote_urls(root).is_empty() {
        return Ok(Vec::new());
    }
    let out = run({
        let mut c = git(root);
        c.args(["log", "--format=%h %s", &format!("--max-count={max}"), "HEAD", "--not", "--remotes", "--"]);
        c
    })?;
    Ok(text(out).lines().map(str::to_owned).collect())
}

/// Uncommitted changes to tracked files (staged and not) as one patch against `HEAD`, read up to
/// `max` bytes (`true` when there was more: git is stopped, the rest never held in memory).
pub fn worktree_patch(root: &Path, max: usize) -> Result<(String, bool), String> {
    use std::io::Read;
    let mut cmd = git(root);
    cmd.args(["diff", "--no-color", "--no-ext-diff", "HEAD", "--"]).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("no se pudo ejecutar git: {e}"))?;
    let mut out = Vec::new();
    let read = child.stdout.take().expect("piped stdout").take(max as u64 + 1).read_to_end(&mut out);
    let more = out.len() > max;
    if more {
        out.truncate(max);
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    read.map_err(|e| e.to_string())?;
    if !more && !status.success() {
        return Err("git diff falló".into());
    }
    Ok((String::from_utf8_lossy(&out).into_owned(), more))
}

pub fn last_message(root: &Path) -> Option<String> {
    let out = run({
        let mut c = git(root);
        c.args(["log", "-1", "--format=%B"]);
        c
    })
    .ok()?;
    Some(text(out).trim().to_string())
}

pub fn push(root: &Path) -> Result<String, String> {
    let upstream = run({
        let mut c = git(root);
        c.args(["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]);
        c
    })
    .is_ok();
    let mut c = git(root);
    c.arg("push");
    if !upstream {
        c.args(["-u", "origin", "HEAD"]);
    }
    let out = run(c)?;
    Ok(String::from_utf8_lossy(&out.stderr).trim().to_string())
}

pub fn pull(root: &Path) -> Result<String, String> {
    let mut c = git(root);
    c.arg("pull");
    let out = run(c)?;
    Ok(text(out).trim().to_string())
}

// ---------------------------------------------------------------------------------------------
// Stash

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stash {
    pub index: u32,
    pub message: String,
    pub time: i64,
}

pub fn stash_list(root: &Path) -> Result<Vec<Stash>, String> {
    let out = run({
        let mut c = git(root);
        c.args(["stash", "list", "--format=%gd%x1f%ct%x1f%gs"]);
        c
    })?;
    Ok(text(out)
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\x1f');
            let name = parts.next()?;
            let index = name.strip_prefix("stash@{")?.strip_suffix('}')?.parse().ok()?;
            let time = parts.next()?.parse().unwrap_or(0);
            Some(Stash { index, time, message: parts.next().unwrap_or("").to_string() })
        })
        .collect())
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum StashMode {
    /// Everything, untracked included (`-u`).
    All,
    Tracked,
    Staged,
}

pub fn stash_push(root: &Path, mode: StashMode, message: &str) -> Result<(), String> {
    let mut c = git(root);
    c.args(["stash", "push"]);
    match mode {
        StashMode::All => c.arg("-u"),
        StashMode::Tracked => &mut c,
        StashMode::Staged => c.arg("--staged"),
    };
    if !message.trim().is_empty() {
        c.arg("-m").arg(message.trim());
    }
    let out = run(c)?;
    if text(out).contains("No local changes to save") {
        return Err("No hay cambios para guardar en el stash.".into());
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum StashAction {
    Apply,
    Pop,
    Drop,
}

pub fn stash_action(root: &Path, index: u32, action: StashAction) -> Result<(), String> {
    let verb = match action {
        StashAction::Apply => "apply",
        StashAction::Pop => "pop",
        StashAction::Drop => "drop",
    };
    let mut c = git(root);
    c.args(["stash", verb, &format!("stash@{{{index}}}")]);
    run(c).map(|_| ())
}

pub fn stash_clear(root: &Path) -> Result<(), String> {
    let mut c = git(root);
    c.args(["stash", "clear"]);
    run(c).map(|_| ())
}

// ---------------------------------------------------------------------------------------------
// History

pub const LOG_PAGE: u32 = 300;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub short: String,
    pub parents: Vec<String>,
    pub author: String,
    pub time: i64,
    pub refs: Vec<String>,
    pub subject: String,
}

fn parse_log(raw: &str) -> Vec<Commit> {
    raw.split('\x1e')
        .filter_map(|record| {
            let record = record.trim_start_matches('\n');
            if record.is_empty() {
                return None;
            }
            let f: Vec<&str> = record.splitn(7, '\x1f').collect();
            if f.len() < 7 {
                return None;
            }
            Some(Commit {
                hash: f[0].into(),
                short: f[1].into(),
                parents: f[2].split(' ').filter(|p| !p.is_empty()).map(String::from).collect(),
                author: f[3].into(),
                time: f[4].parse().unwrap_or(0),
                refs: f[5].split(", ").filter(|r| !r.is_empty()).map(String::from).collect(),
                subject: f[6].trim_end().into(),
            })
        })
        .collect()
}

/// One page of history. `branch` empty means all refs; `query` filters messages literally.
pub fn log(root: &Path, branch: &str, query: &str, skip: u32) -> Result<Vec<Commit>, String> {
    let mut c = git(root);
    c.args(["log", "--date-order", "--format=%x1e%H%x1f%h%x1f%P%x1f%an%x1f%ct%x1f%D%x1f%s"]);
    c.arg(format!("--max-count={LOG_PAGE}")).arg(format!("--skip={skip}"));
    if !query.trim().is_empty() {
        c.args(["--fixed-strings", "-i"]).arg(format!("--grep={}", query.trim()));
    }
    if branch.is_empty() {
        c.arg("--all");
    } else {
        valid_rev(branch)?;
        c.arg(branch);
    }
    c.arg("--");
    match run(c) {
        Ok(out) => Ok(parse_log(&text(out))),
        Err(e) if e.contains("does not have any commits") => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

pub fn branches(root: &Path) -> Result<Vec<String>, String> {
    let out = run({
        let mut c = git(root);
        c.args(["for-each-ref", "--format=%(refname:short)", "refs/heads", "refs/remotes"]);
        c
    })?;
    Ok(text(out).lines().filter(|l| !l.ends_with("/HEAD") && !l.is_empty()).map(String::from).collect())
}

/// Local branches, remote branches and tags for ref comparison pickers.
pub fn refs(root: &Path) -> Result<Vec<String>, String> {
    let out = run({
        let mut c = git(root);
        c.args([
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ]);
        c
    })?;
    Ok(text(out).lines().filter(|l| !l.ends_with("/HEAD") && !l.is_empty()).map(String::from).collect())
}

/// `(name, fetch URL)` of every remote.
pub fn remote_urls(root: &Path) -> Vec<(String, String)> {
    let Ok(out) = run({
        let mut c = git(root);
        c.args(["config", "--get-regexp", r"^remote\..*\.url$"]);
        c
    }) else {
        return Vec::new();
    };
    text(out)
        .lines()
        .filter_map(|line| {
            let (key, url) = line.split_once(' ')?;
            let name = key.strip_prefix("remote.")?.strip_suffix(".url")?;
            Some((name.to_string(), url.trim().to_string()))
        })
        .collect()
}

/// Fetches `refspecs` (refs or commit hashes) from `source` (remote name or URL) as bare objects:
/// no tags, no `FETCH_HEAD`, no local refs, so branches and the working tree stay untouched.
/// Killed after `timeout`; never prompts for credentials.
pub fn fetch_objects(root: &Path, source: &str, refspecs: &[String], timeout: Duration) -> Result<(), String> {
    if source.is_empty() || source.starts_with('-') {
        return Err(format!("origen de fetch inválido: {source}"));
    }
    for spec in refspecs {
        if spec.is_empty() || spec.starts_with('-') || spec.contains(':') || spec.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(format!("referencia inválida: {spec}"));
        }
    }
    let mut c = git(root);
    c.args(["fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--no-recurse-submodules", "--", source]);
    c.args(refspecs);
    c.stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("no se pudo ejecutar git: {e}"))?;
    let mut stderr = child.stderr.take().ok_or("sin stderr de git")?;
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut std::io::Read::take(&mut stderr, 64 * 1024), &mut buf);
        buf
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("git fetch tardó más de {} s", timeout.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let err = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).trim().to_string();
    if status.success() {
        Ok(())
    } else {
        Err(if err.is_empty() { "git fetch falló".to_string() } else { err })
    }
}

/// True when `rev` resolves to an existing commit object in the local repository.
pub fn has_commit(root: &Path, rev: &str) -> bool {
    if valid_rev(rev).is_err() {
        return false;
    }
    let mut c = git(root);
    c.args(["cat-file", "-e", &format!("{rev}^{{commit}}")]);
    c.stdout(Stdio::null()).stderr(Stdio::null());
    c.status().is_ok_and(|s| s.success())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompareFile {
    pub status: char,
    pub path: String,
    pub orig: Option<String>,
    pub additions: Option<u32>,
    pub deletions: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompareSummary {
    pub base: String,
    pub head: String,
    pub resolved_base: String,
    pub resolved_head: String,
    pub three_dot: bool,
    pub files: Vec<CompareFile>,
    pub truncated: bool,
    pub commits: u32,
    /// Newest commits in `base..head` (at most `MAX_COMPARE_LOG`), for the comparison summary.
    pub log: Vec<Commit>,
}

fn rev_parse_commit(root: &Path, rev: &str) -> Result<String, String> {
    valid_rev(rev)?;
    let out = run({
        let mut c = git(root);
        c.args(["rev-parse", "--verify", &format!("{rev}^{{commit}}")]);
        c
    })
    .map_err(|_| format!("referencia no encontrada: {rev}"))?;
    Ok(text(out).trim().to_string())
}

fn merge_base(root: &Path, a: &str, b: &str) -> Result<String, String> {
    let mb = run({
        let mut c = git(root);
        c.args(["merge-base", a, b]);
        c
    })
    .map_err(|_| "las referencias no comparten historial común; cambia a comparación directa (..)".to_string())?;
    Ok(text(mb).trim().to_string())
}

fn resolve_compare_pair(root: &Path, base: &str, head: &str, three_dot: bool) -> Result<(String, String), String> {
    if base == LOCAL_REF && head == LOCAL_REF {
        return Ok((LOCAL_REF.to_string(), LOCAL_REF.to_string()));
    }
    if head == LOCAL_REF {
        let base_sha = rev_parse_commit(root, base)?;
        if !three_dot {
            return Ok((base_sha, LOCAL_REF.to_string()));
        }
        let head_sha = rev_parse_commit(root, "HEAD")
            .map_err(|_| "no hay commits en HEAD para calcular el ancestro común; cambia a comparación directa (..)".to_string())?;
        return Ok((merge_base(root, &base_sha, &head_sha)?, LOCAL_REF.to_string()));
    }
    if base == LOCAL_REF {
        let head_sha = rev_parse_commit(root, head)?;
        return Ok((LOCAL_REF.to_string(), head_sha));
    }
    let base_sha = rev_parse_commit(root, base)?;
    let head_sha = rev_parse_commit(root, head)?;
    if !three_dot {
        return Ok((base_sha, head_sha));
    }
    Ok((merge_base(root, &base_sha, &head_sha)?, head_sha))
}

fn safe_worktree_path(root: &Path, rel: &str) -> Option<std::path::PathBuf> {
    use std::path::Component;
    let p = Path::new(rel);
    if p.as_os_str().is_empty()
        || p.components().any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return None;
    }
    let canon_root = std::fs::canonicalize(root).ok()?;
    let canon_full = std::fs::canonicalize(root.join(p)).ok()?;
    if !canon_full.starts_with(&canon_root) {
        return None;
    }
    let meta = std::fs::metadata(&canon_full).ok()?;
    if !meta.is_file() || meta.len() > MAX_SHOW_BYTES as u64 {
        return None;
    }
    Some(canon_full)
}

fn read_worktree_bytes(root: &Path, rel: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let full = safe_worktree_path(root, rel)?;
    let file = std::fs::File::open(full).ok()?;
    let mut buf = Vec::new();
    file.take((MAX_SHOW_BYTES + 1) as u64).read_to_end(&mut buf).ok()?;
    (buf.len() <= MAX_SHOW_BYTES).then_some(buf)
}

fn read_worktree_text(root: &Path, rel: &str) -> Option<String> {
    read_worktree_bytes(root, rel).map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn count_byte_lines(bytes: &[u8]) -> u32 {
    if bytes.is_empty() {
        return 0;
    }
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count();
    let count = newlines + usize::from(!bytes.ends_with(b"\n"));
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn worktree_line_stat(root: &Path, rel: &str) -> Option<u32> {
    let bytes = read_worktree_bytes(root, rel)?;
    (!bytes.contains(&0)).then(|| count_byte_lines(&bytes))
}

fn untracked_files(root: &Path) -> Vec<String> {
    run({
        let mut c = git(root);
        c.args(["ls-files", "--others", "--exclude-standard", "-z"]);
        c
    })
    .map(|o| {
        text(o)
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    })
    .unwrap_or_default()
}

fn parse_name_status_z(raw: &str, limit: usize) -> (Vec<CompareFile>, bool) {
    let mut fields = raw.split('\0').filter(|f| !f.is_empty());
    let mut files = Vec::new();
    let mut truncated = false;
    while let Some(code) = fields.next() {
        let status = code.chars().next().unwrap_or('M');
        let (orig, path) = if matches!(status, 'R' | 'C') {
            let orig = fields.next().map(String::from);
            let Some(path) = fields.next() else { break };
            (orig, path)
        } else {
            let Some(path) = fields.next() else { break };
            (None, path)
        };
        if files.len() >= limit {
            truncated = true;
            break;
        }
        files.push(CompareFile { status, path: path.into(), orig, additions: None, deletions: None });
    }
    (files, truncated)
}

fn parse_numstat_z(raw: &str) -> std::collections::HashMap<String, (Option<u32>, Option<u32>)> {
    let mut stats = std::collections::HashMap::new();
    let mut parts = raw.split('\0');
    while let Some(entry) = parts.next() {
        if entry.is_empty() {
            continue;
        }
        let mut cols = entry.splitn(3, '\t');
        let Some(add_s) = cols.next() else { continue };
        let Some(del_s) = cols.next() else { continue };
        let Some(path_col) = cols.next() else { continue };
        let path = if path_col.is_empty() {
            // Rename/copy entry in `git diff --numstat -z`: `<add>\t<del>\t\0<orig>\0<new>\0`
            let _orig = parts.next();
            match parts.next() {
                Some(new_path) if !new_path.is_empty() => new_path,
                _ => continue,
            }
        } else {
            path_col
        };
        let add = add_s.parse::<u32>().ok();
        let del = del_s.parse::<u32>().ok();
        stats.insert(path.to_string(), (add, del));
    }
    stats
}

/// Files changed between `base` and `head` (`base...head` merge-base when `three_dot`, direct `base..head` otherwise).
/// Either side may be [`LOCAL_REF`] to compare against the current working tree (including untracked files).
pub fn compare_files(root: &Path, base: &str, head: &str, three_dot: bool) -> Result<CompareSummary, String> {
    let (resolved_base, resolved_head) = resolve_compare_pair(root, base, head, three_dot)?;
    if resolved_base == LOCAL_REF && resolved_head == LOCAL_REF {
        return Ok(CompareSummary {
            base: base.to_string(),
            head: head.to_string(),
            resolved_base,
            resolved_head,
            three_dot,
            files: Vec::new(),
            truncated: false,
            commits: 0,
            log: Vec::new(),
        });
    }

    let local_base = resolved_base == LOCAL_REF;
    let local_head = resolved_head == LOCAL_REF;
    let involves_local = local_base || local_head;

    let ns_out = run({
        let mut c = git(root);
        c.args(["diff", "-M", "--name-status", "-z"]);
        if local_base {
            c.args(["-R", &resolved_head, "--"]);
        } else if local_head {
            c.args([&resolved_base, "--"]);
        } else {
            c.args([&resolved_base, &resolved_head, "--"]);
        }
        c
    })?;
    let (mut files, mut truncated) = parse_name_status_z(&text(ns_out), MAX_COMPARE_FILES);
    if !files.is_empty() {
        if let Ok(num_out) = run({
            let mut c = git(root);
            c.args(["diff", "-M", "--numstat", "-z"]);
            if local_base {
                c.args(["-R", &resolved_head, "--"]);
            } else if local_head {
                c.args([&resolved_base, "--"]);
            } else {
                c.args([&resolved_base, &resolved_head, "--"]);
            }
            c
        }) {
            let stats = parse_numstat_z(&text(num_out));
            for f in &mut files {
                if let Some(&(add, del)) = stats.get(&f.path) {
                    f.additions = add;
                    f.deletions = del;
                }
            }
        }
    }

    if involves_local && !truncated {
        let seen: std::collections::HashSet<String> = files.iter().map(|f| f.path.clone()).collect();
        for path in untracked_files(root) {
            if seen.contains(&path) {
                continue;
            }
            if files.len() >= MAX_COMPARE_FILES {
                truncated = true;
                break;
            }
            let lines = worktree_line_stat(root, &path);
            let (status, additions, deletions) = if local_base {
                ('D', lines.map(|_| 0), lines)
            } else {
                ('A', lines, lines.map(|_| 0))
            };
            files.push(CompareFile { status, path, orig: None, additions, deletions });
        }
    }

    let range = if local_base {
        format!("HEAD..{resolved_head}")
    } else if local_head {
        format!("{resolved_base}..HEAD")
    } else {
        format!("{resolved_base}..{resolved_head}")
    };
    let commits = run({
        let mut c = git(root);
        c.args(["rev-list", "--count", &range]);
        c
    })
    .ok()
    .and_then(|o| text(o).trim().parse::<u32>().ok())
    .unwrap_or(0);
    let log = run({
        let mut c = git(root);
        c.args(["log", "--format=%x1e%H%x1f%h%x1f%P%x1f%an%x1f%ct%x1f%D%x1f%s"]);
        c.arg(format!("--max-count={MAX_COMPARE_LOG}"));
        c.arg(&range).arg("--");
        c
    })
    .map(|o| parse_log(&text(o)))
    .unwrap_or_default();

    Ok(CompareSummary {
        base: base.to_string(),
        head: head.to_string(),
        resolved_base,
        resolved_head,
        three_dot: three_dot && !local_base,
        files,
        truncated,
        commits,
        log,
    })
}

/// Both sides and hunks of a file between `base` and `head`.
pub fn compare_diff(
    root: &Path,
    base: &str,
    head: &str,
    path: &str,
    orig: Option<&str>,
    three_dot: bool,
) -> Result<Diff, String> {
    let (resolved_base, resolved_head) = resolve_compare_pair(root, base, head, three_dot)?;
    Ok(compare_diff_resolved(root, &resolved_base, &resolved_head, path, orig))
}

fn compare_diff_resolved(root: &Path, resolved_base: &str, resolved_head: &str, path: &str, orig: Option<&str>) -> Diff {
    let base_path = orig.unwrap_or(path);
    let local_base = resolved_base == LOCAL_REF;
    let local_head = resolved_head == LOCAL_REF;

    if local_base && local_head {
        let content = read_worktree_text(root, path).unwrap_or_default();
        let binary = content.contains('\0');
        return Diff { original: content.clone(), modified: content, hunks: Vec::new(), binary };
    }

    let original = if local_base {
        read_worktree_text(root, base_path).unwrap_or_default()
    } else {
        show(root, &format!("{resolved_base}:{base_path}")).unwrap_or_default()
    };
    let modified = if local_head {
        read_worktree_text(root, path).unwrap_or_default()
    } else {
        show(root, &format!("{resolved_head}:{path}")).unwrap_or_default()
    };
    let binary = original.contains('\0') || modified.contains('\0');
    let hunks = if binary {
        Vec::new()
    } else if local_head && orig.is_none() && original.is_empty() && !modified.is_empty() {
        let lines = count_byte_lines(modified.as_bytes());
        if lines > 0 {
            vec![Hunk { old_start: 0, old_lines: 0, new_start: 1, new_lines: lines }]
        } else {
            Vec::new()
        }
    } else if local_base && orig.is_none() && modified.is_empty() && !original.is_empty() {
        let lines = count_byte_lines(original.as_bytes());
        if lines > 0 {
            vec![Hunk { old_start: 1, old_lines: lines, new_start: 0, new_lines: 0 }]
        } else {
            Vec::new()
        }
    } else {
        let mut c = git(root);
        c.args(["diff", "-U0", "--no-color", "--no-ext-diff"]);
        if local_head {
            match orig {
                Some(o) => c.args(["-M", resolved_base, "--", o, path]),
                None => c.args(["--no-renames", resolved_base, "--", path]),
            };
        } else if local_base {
            match orig {
                Some(o) => c.args(["-R", "-M", resolved_head, "--", o, path]),
                None => c.args(["-R", "--no-renames", resolved_head, "--", path]),
            };
        } else {
            match orig {
                // A renamed or copied file: diff the two blobs directly. Diffing both paths with
                // `--no-renames` would yield a whole-file deletion plus a whole-file addition.
                Some(o) => c.args([format!("{resolved_base}:{o}"), format!("{resolved_head}:{path}")]),
                None => c.args(["--no-renames", resolved_base, resolved_head, "--", path]),
            };
        }
        run(c)
            .ok()
            .map(|out| parse_patch(&text(out)).hunks.into_iter().map(|(h, _)| h).collect())
            .unwrap_or_default()
    };
    Diff { original, modified, hunks, binary }
}

/// Loads a bounded batch of file diffs between `base` and `head`, resolving refs once.
pub fn compare_diff_batch(
    root: &Path,
    base: &str,
    head: &str,
    files: &[DiffTarget],
    three_dot: bool,
) -> Result<Vec<Diff>, String> {
    if files.len() > MAX_DIFF_BATCH {
        return Err(format!("lote demasiado grande (máximo {MAX_DIFF_BATCH} archivos)"));
    }
    let (resolved_base, resolved_head) = resolve_compare_pair(root, base, head, three_dot)?;
    Ok(files
        .iter()
        .map(|f| compare_diff_resolved(root, &resolved_base, &resolved_head, &f.path, f.orig.as_deref()))
        .collect())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommitFile {
    pub status: char,
    pub path: String,
    pub orig: Option<String>,
}

pub fn commit_files(root: &Path, commit: &str) -> Result<Vec<CommitFile>, String> {
    valid_rev(commit)?;
    let out = run({
        let mut c = git(root);
        c.args(["diff-tree", "--no-commit-id", "-r", "-M", "--name-status", "-z", "--root", commit]);
        c
    })?;
    let raw = text(out);
    let mut fields = raw.split('\0').filter(|f| !f.is_empty());
    let mut files = Vec::new();
    while let Some(code) = fields.next() {
        let status = code.chars().next().unwrap_or('M');
        if matches!(status, 'R' | 'C') {
            let orig = fields.next().map(String::from);
            let Some(path) = fields.next() else { break };
            files.push(CommitFile { status, path: path.into(), orig });
        } else {
            let Some(path) = fields.next() else { break };
            files.push(CommitFile { status, path: path.into(), orig: None });
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Repo(PathBuf);

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Repo {
        fn new(tag: &str) -> Repo {
            let dir = std::env::temp_dir().join(format!("capy-git-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let repo = Repo(dir);
            repo.git(&["init", "-q", "-b", "main"]);
            repo.git(&["config", "user.name", "test"]);
            repo.git(&["config", "user.email", "test@example.com"]);
            repo.git(&["config", "commit.gpgsign", "false"]);
            repo
        }

        fn git(&self, args: &[&str]) -> String {
            let mut c = git(&self.0);
            c.args(args);
            text(run(c).unwrap())
        }

        fn write(&self, path: &str, body: &str) {
            let p = self.0.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }

        fn read(&self, path: &str) -> String {
            std::fs::read_to_string(self.0.join(path)).unwrap()
        }

        fn status(&self) -> Status {
            status(&self.0).unwrap().unwrap()
        }
    }

    #[test]
    fn fetches_pr_commits_as_bare_objects_without_touching_refs() {
        let upstream = Repo::new("fetch-up");
        upstream.write("a.txt", "one\n");
        upstream.git(&["add", "."]);
        upstream.git(&["commit", "-qm", "base"]);
        let base = upstream.git(&["rev-parse", "HEAD"]).trim().to_string();
        upstream.git(&["checkout", "-qb", "feature"]);
        upstream.write("a.txt", "one\ntwo\n");
        upstream.git(&["commit", "-qam", "head"]);
        let head = upstream.git(&["rev-parse", "HEAD"]).trim().to_string();
        upstream.git(&["update-ref", "refs/pull/7/head", &head]);
        upstream.git(&["checkout", "-q", "main"]);
        upstream.git(&["branch", "-qD", "feature"]);

        let local = Repo::new("fetch-down");
        local.git(&["remote", "add", "origin", upstream.0.to_str().unwrap()]);
        assert_eq!(remote_urls(&local.0), vec![("origin".to_string(), upstream.0.to_string_lossy().to_string())]);
        assert!(!has_commit(&local.0, &head));
        let specs = vec!["pull/7/head".to_string(), base.clone()];
        fetch_objects(&local.0, "origin", &specs, Duration::from_secs(30)).unwrap();
        assert!(has_commit(&local.0, &head) && has_commit(&local.0, &base));
        assert_eq!(local.git(&["for-each-ref"]).trim(), "", "no refs created");
        assert!(!local.0.join(".git/FETCH_HEAD").exists());
        let sum = compare_files(&local.0, &base, &head, true).unwrap();
        assert_eq!(sum.files.len(), 1);

        assert!(fetch_objects(&local.0, "--upload-pack=x", &specs, Duration::from_secs(5)).is_err());
        assert!(fetch_objects(&local.0, "origin", &["a:b".to_string()], Duration::from_secs(5)).is_err());
        assert!(fetch_objects(&local.0, "origin", &["pull/99/head".to_string()], Duration::from_secs(30)).is_err());
    }

    fn lines(n: u32) -> String {
        (1..=n).map(|i| format!("line {i}\n")).collect()
    }

    #[test]
    fn parses_porcelain_v2_with_renames_conflicts_and_branch() {
        let raw = "# branch.oid abc\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 h1 h2 src/a b.rs\0\
2 R. N... 100644 100644 100644 h1 h2 R100 new.rs\0old.rs\0\
u UU N... 100644 100644 100644 100644 h1 h2 h3 c.rs\0? n.txt\0";
        let s = parse_status(raw);
        assert_eq!((s.branch.as_deref(), s.upstream.as_deref(), s.ahead, s.behind, s.has_head), (Some("main"), Some("origin/main"), 2, 1, true));
        assert_eq!(s.entries[0], Entry { path: "src/a b.rs".into(), orig: None, x: '.', y: 'M', conflict: false, untracked: false });
        assert_eq!(s.entries[1].orig.as_deref(), Some("old.rs"));
        assert_eq!(s.entries[1].x, 'R');
        assert!(s.entries[2].conflict);
        assert!(s.entries[3].untracked && s.entries[3].path == "n.txt");
    }

    #[test]
    fn stage_unstage_discard_and_commit() {
        let repo = Repo::new("files");
        assert!(status(&std::env::temp_dir().join("capy-definitely-not-a-repo-xyz")).unwrap().is_none());
        repo.write("a.txt", "one\n");
        let s = repo.status();
        assert!(!s.has_head && s.entries[0].untracked);
        stage(&repo.0, &["a.txt".into()]).unwrap();
        unstage(&repo.0, &["a.txt".into()]).unwrap();
        assert!(repo.status().entries[0].untracked, "unstage works before the first commit");
        assert_eq!(commit(&repo.0, "  ", CommitMode::Smart).unwrap_err(), "Escribe un mensaje de commit.");
        assert!(commit(&repo.0, "first", CommitMode::Smart).unwrap().ends_with("first"), "smart commit stages everything");
        assert!(repo.status().entries.is_empty());
        assert!(commit(&repo.0, "nothing", CommitMode::Staged).is_err());

        repo.write("a.txt", "two\n");
        discard(&repo.0, &["a.txt".into()]).unwrap();
        assert_eq!(repo.read("a.txt"), "one\n");

        repo.write("a.txt", "three\n");
        stage(&repo.0, &["a.txt".into()]).unwrap();
        assert_eq!(repo.status().entries[0].x, 'M');
        commit(&repo.0, "", CommitMode::Amend).unwrap();
        assert_eq!(last_message(&repo.0).as_deref(), Some("first"));
        assert_eq!(repo.git(&["rev-list", "--count", "HEAD"]).trim(), "1");
        assert!(!head_pushed(&repo.0));
    }

    #[test]
    fn hunks_stage_unstage_and_revert_one_block() {
        let repo = Repo::new("hunks");
        repo.write("f.txt", &lines(20));
        commit(&repo.0, "base", CommitMode::Smart).unwrap();
        let edited = lines(20).replace("line 2\n", "line two\n").replace("line 18\n", "line eighteen\n");
        repo.write("f.txt", &edited);

        let d = diff(&repo.0, "f.txt", None, false).unwrap();
        assert_eq!(d.hunks.len(), 2);
        assert_eq!(d.modified, edited);
        assert_eq!(d.hunks[1], Hunk { old_start: 18, old_lines: 1, new_start: 18, new_lines: 1 });

        apply_hunk(&repo.0, "f.txt", d.hunks[0], HunkAction::Stage).unwrap();
        let staged = diff(&repo.0, "f.txt", None, true).unwrap();
        assert_eq!(staged.hunks.len(), 1);
        assert!(staged.modified.contains("line two") && !staged.modified.contains("eighteen"));
        assert!(apply_hunk(&repo.0, "f.txt", d.hunks[0], HunkAction::Stage).is_err(), "stale hunks are refused");

        apply_hunk(&repo.0, "f.txt", staged.hunks[0], HunkAction::Unstage).unwrap();
        assert!(diff(&repo.0, "f.txt", None, true).unwrap().hunks.is_empty());

        let unstaged = diff(&repo.0, "f.txt", None, false).unwrap();
        apply_hunk(&repo.0, "f.txt", unstaged.hunks[1], HunkAction::Revert).unwrap();
        assert_eq!(repo.read("f.txt"), lines(20).replace("line 2\n", "line two\n"));
    }

    #[test]
    fn stash_push_list_apply_drop_and_clear() {
        let repo = Repo::new("stash");
        repo.write("a.txt", "one\n");
        commit(&repo.0, "base", CommitMode::Smart).unwrap();
        assert_eq!(stash_push(&repo.0, StashMode::All, "").unwrap_err(), "No hay cambios para guardar en el stash.");

        repo.write("a.txt", "two\n");
        repo.write("new.txt", "untracked\n");
        stash_push(&repo.0, StashMode::Tracked, "tracked only").unwrap();
        assert_eq!(repo.read("a.txt"), "one\n");
        assert!(repo.0.join("new.txt").exists(), "tracked mode leaves untracked files");
        stash_push(&repo.0, StashMode::All, "with untracked").unwrap();
        assert!(!repo.0.join("new.txt").exists());

        let list = stash_list(&repo.0).unwrap();
        assert_eq!(list.iter().map(|s| (s.index, s.message.ends_with("with untracked"))).collect::<Vec<_>>(), [(0, true), (1, false)]);
        stash_action(&repo.0, 0, StashAction::Pop).unwrap();
        assert!(repo.0.join("new.txt").exists());
        stash_action(&repo.0, 0, StashAction::Apply).unwrap();
        assert_eq!(repo.read("a.txt"), "two\n");
        stash_action(&repo.0, 0, StashAction::Drop).unwrap();
        assert!(stash_list(&repo.0).unwrap().is_empty());

        repo.write("b.txt", "b\n");
        stage(&repo.0, &["b.txt".into()]).unwrap();
        stash_push(&repo.0, StashMode::Staged, "staged").unwrap();
        assert!(!repo.0.join("b.txt").exists());
        stash_clear(&repo.0).unwrap();
        assert!(stash_list(&repo.0).unwrap().is_empty());
    }

    #[test]
    fn log_search_branches_and_commit_files() {
        let repo = Repo::new("log");
        assert!(log(&repo.0, "", "", 0).unwrap().is_empty(), "empty repos have no history");
        repo.write("a.txt", "1\n");
        commit(&repo.0, "feat: first thing", CommitMode::Smart).unwrap();
        repo.git(&["checkout", "-q", "-b", "side"]);
        repo.write("b.txt", "2\n");
        commit(&repo.0, "fix: Second", CommitMode::Smart).unwrap();
        repo.git(&["mv", "a.txt", "c.txt"]);
        commit(&repo.0, "refactor: rename", CommitMode::Smart).unwrap();

        let all = log(&repo.0, "", "", 0).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].parents, vec![all[1].hash.clone()]);
        assert!(all[0].refs.iter().any(|r| r.contains("side")));
        assert_eq!(log(&repo.0, "main", "", 0).unwrap().len(), 1);
        assert_eq!(log(&repo.0, "", "SECOND", 0).unwrap()[0].subject, "fix: Second");
        assert!(log(&repo.0, "", "(", 0).unwrap().is_empty(), "queries are literal, not regex");
        assert!(log(&repo.0, "--output=/tmp/x", "", 0).is_err());
        assert_eq!(branches(&repo.0).unwrap(), ["main", "side"]);

        let files = commit_files(&repo.0, &all[0].hash).unwrap();
        assert_eq!(files, [CommitFile { status: 'R', path: "c.txt".into(), orig: Some("a.txt".into()) }]);
        let d = commit_diff(&repo.0, &all[1].hash, "b.txt", None).unwrap();
        assert_eq!((d.original.as_str(), d.modified.as_str()), ("", "2\n"));
        assert_eq!(commit_files(&repo.0, &all[2].hash).unwrap()[0].path, "a.txt", "root commits list their files");
    }

    #[test]
    fn untracked_files_go_to_the_trash_only_inside_the_repo() {
        let repo = Repo::new("trash");
        assert!(delete_untracked(&repo.0, &["../escape".into()]).is_err());
    }

    #[test]
    fn discover_repos_respects_depth_skips_heavy_dirs_and_finds_git_files() {
        let base = std::env::temp_dir().join(format!("capy-discover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("a/.git")).unwrap();
        std::fs::create_dir_all(base.join("lvl1/b/.git")).unwrap();
        std::fs::create_dir_all(base.join("lvl1/lvl2/c")).unwrap();
        std::fs::write(base.join("lvl1/lvl2/c/.git"), "gitdir: /tmp/fake\n").unwrap();
        std::fs::create_dir_all(base.join("lvl1/lvl2/lvl3/too_deep/.git")).unwrap();
        std::fs::create_dir_all(base.join("node_modules/ignored_pkg/.git")).unwrap();
        std::fs::create_dir_all(base.join("target/ignored_build/.git")).unwrap();

        let depth1 = discover_repos(&base, 1).unwrap();
        assert_eq!(depth1, vec![base.join("a").to_string_lossy().into_owned()]);

        let depth3 = discover_repos(&base, DEFAULT_SCAN_DEPTH).unwrap();
        assert_eq!(
            depth3,
            vec![
                base.join("a").to_string_lossy().into_owned(),
                base.join("lvl1/b").to_string_lossy().into_owned(),
                base.join("lvl1/lvl2/c").to_string_lossy().into_owned(),
            ]
        );

        let depth4 = discover_repos(&base, 4).unwrap();
        assert_eq!(depth4.len(), 4);
        assert!(discover_repos(&base.join("missing"), 3).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn parses_and_lists_git_worktrees_and_resolves_git_dir() {
        let parsed = parse_worktrees(
            "worktree /repo/main\nHEAD abc\nbranch refs/heads/main\n\n\
             worktree /repo/feat\nHEAD def\nbranch refs/heads/feat/ui\n\n\
             worktree /repo/det\nHEAD 123\ndetached\n",
        );
        assert_eq!(
            parsed,
            vec![
                Worktree { path: "/repo/main".into(), branch: Some("main".into()), bare: false, detached: false, main: true },
                Worktree { path: "/repo/feat".into(), branch: Some("feat/ui".into()), bare: false, detached: false, main: false },
                Worktree { path: "/repo/det".into(), branch: None, bare: false, detached: true, main: false },
            ]
        );

        let repo = Repo::new("worktrees");
        repo.write("a.txt", "1\n");
        commit(&repo.0, "init", CommitMode::Smart).unwrap();
        let wt_dir = std::env::temp_dir().join(format!("capy-wt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&wt_dir);
        repo.git(&["worktree", "add", "-b", "wt-branch", wt_dir.to_str().unwrap()]);

        let list = worktrees(&repo.0).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].main);
        assert!(!list[1].main);
        assert_eq!(list[1].branch.as_deref(), Some("wt-branch"));

        let resolved = resolve_git_dir(&wt_dir);
        assert!(resolved.is_dir(), "worktree .git file resolves to real gitdir");
        assert!(!is_linked_worktree(&repo.0));
        assert!(is_linked_worktree(&wt_dir));
        assert!(!status(&repo.0).unwrap().unwrap().worktree);
        assert!(status(&wt_dir).unwrap().unwrap().worktree);
        let watched = watch_dirs_many(&[repo.0.clone(), wt_dir.clone()]);
        assert!(watched.contains(&repo.0.join(".git")));
        assert!(watched.contains(&resolved));

        let _ = std::fs::remove_dir_all(&wt_dir);
    }

    #[test]
    fn compare_files_and_diff_three_dot_vs_two_dot_and_renames() {
        let repo = Repo::new("compare");
        repo.write("shared.txt", "line1\nline2\n");
        repo.write("old.txt", "rename me\ncontent\n");
        repo.write("remove.txt", "bye\n");
        repo.write("move.txt", "a\nb\nc\nd\ne\nf\n");
        commit(&repo.0, "base", CommitMode::Smart).unwrap();
        let base_sha = repo.git(&["rev-parse", "HEAD"]).trim().to_string();

        repo.git(&["checkout", "-q", "-b", "feat"]);
        repo.write("shared.txt", "line1\nline2-feat\nline3\n");
        repo.write("added.txt", "new file\n");
        let _ = std::fs::remove_file(repo.0.join("remove.txt"));
        repo.git(&["mv", "old.txt", "renamed.txt"]);
        repo.git(&["mv", "move.txt", "moved.txt"]);
        repo.write("moved.txt", "a\nb\nC\nd\ne\nf\n");
        repo.git(&["add", "-A"]);
        commit(&repo.0, "feat changes", CommitMode::Smart).unwrap();
        let feat_sha = repo.git(&["rev-parse", "HEAD"]).trim().to_string();

        // Advance main after branch point so 3-dot and 2-dot diverge.
        repo.git(&["checkout", "-q", "main"]);
        repo.write("main_only.txt", "only on main\n");
        commit(&repo.0, "main advance", CommitMode::Smart).unwrap();

        let three = compare_files(&repo.0, "main", "feat", true).unwrap();
        assert_eq!(three.resolved_base, base_sha);
        assert_eq!(three.resolved_head, feat_sha);
        assert_eq!(three.commits, 1);
        assert_eq!(three.log.len(), 1);
        assert_eq!(three.log[0].hash, feat_sha);
        assert_eq!(three.log[0].subject, "feat changes");
        assert_eq!(three.log[0].author, "test");
        assert!(!three.truncated);
        assert!(three.files.iter().all(|f| f.path != "main_only.txt"));
        let shared = three.files.iter().find(|f| f.path == "shared.txt").unwrap();
        assert_eq!(shared.status, 'M');
        assert_eq!(shared.additions, Some(2));
        assert_eq!(shared.deletions, Some(1));
        let renamed = three.files.iter().find(|f| f.path == "renamed.txt").unwrap();
        assert_eq!(renamed.status, 'R');
        assert_eq!(renamed.orig.as_deref(), Some("old.txt"));

        let two = compare_files(&repo.0, "main", "feat", false).unwrap();
        assert!(two.files.iter().any(|f| f.path == "main_only.txt" && f.status == 'D'));

        let d = compare_diff(&repo.0, "main", "feat", "shared.txt", None, true).unwrap();
        assert_eq!(d.original, "line1\nline2\n");
        assert_eq!(d.modified, "line1\nline2-feat\nline3\n");
        assert!(!d.hunks.is_empty());
        assert!(!d.binary);

        let d_ren = compare_diff(&repo.0, "main", "feat", "renamed.txt", Some("old.txt"), true).unwrap();
        assert_eq!(d_ren.original, "rename me\ncontent\n");
        assert_eq!(d_ren.modified, "rename me\ncontent\n");
        assert!(d_ren.hunks.is_empty(), "a pure rename has no changed lines: {:?}", d_ren.hunks);

        // Renamed and edited: only the edited line is a hunk, not the whole file twice.
        let moved = three.files.iter().find(|f| f.path == "moved.txt").unwrap();
        assert_eq!((moved.status, moved.orig.as_deref()), ('R', Some("move.txt")));
        let d_mv = compare_diff(&repo.0, "main", "feat", "moved.txt", Some("move.txt"), true).unwrap();
        assert_eq!(d_mv.hunks.len(), 1, "{:?}", d_mv.hunks);
        assert_eq!((d_mv.hunks[0].old_start, d_mv.hunks[0].old_lines, d_mv.hunks[0].new_lines), (3, 1, 1));

        let batch = compare_diff_batch(
            &repo.0,
            "main",
            "feat",
            &[
                DiffTarget { path: "shared.txt".into(), orig: None },
                DiffTarget { path: "renamed.txt".into(), orig: Some("old.txt".into()) },
            ],
            true,
        )
        .unwrap();
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].modified, "line1\nline2-feat\nline3\n");
        assert_eq!(batch[1].original, "rename me\ncontent\n");

        let too_many: Vec<DiffTarget> = (0..=MAX_DIFF_BATCH)
            .map(|i| DiffTarget { path: format!("f{i}.txt"), orig: None })
            .collect();
        assert!(compare_diff_batch(&repo.0, "main", "feat", &too_many, true).is_err());

        assert!(has_commit(&repo.0, &feat_sha));
        assert!(!has_commit(&repo.0, "0000000000000000000000000000000000000000"));
        assert!(refs(&repo.0).unwrap().iter().any(|r| r == "feat"));

        // Invalid refs rejected
        assert!(compare_files(&repo.0, "-bad", "feat", true).is_err());
        assert!(compare_files(&repo.0, "main..feat", "feat", true).is_err());
        assert!(compare_files(&repo.0, "main", "missing-ref", true).is_err());
    }

    #[test]
    fn parse_name_status_respects_limit() {
        let raw = "M\0a.txt\0A\0b.txt\0D\0c.txt\0";
        let (files, truncated) = parse_name_status_z(raw, 2);
        assert_eq!(files.len(), 2);
        assert!(truncated);
    }

    #[test]
    fn compare_against_local_working_tree_both_directions_and_untracked() {
        let repo = Repo::new("compare_local");
        repo.write("shared.txt", "line1\nline2\n");
        repo.write("remove.txt", "gone\n");
        repo.write("move.txt", "a\nb\nc\nd\ne\nf\n");
        commit(&repo.0, "base", CommitMode::Smart).unwrap();
        let base_sha = repo.git(&["rev-parse", "HEAD"]).trim().to_string();

        repo.git(&["checkout", "-q", "-b", "feat"]);
        repo.write("committed.txt", "on feat\n");
        commit(&repo.0, "feat commit", CommitMode::Smart).unwrap();

        // Advance main so 3-dot and 2-dot diverge.
        repo.git(&["checkout", "-q", "main"]);
        repo.write("main_only.txt", "only on main\n");
        commit(&repo.0, "main advance", CommitMode::Smart).unwrap();

        // Return to feat and make uncommitted + untracked changes.
        repo.git(&["checkout", "-q", "feat"]);
        repo.write("shared.txt", "line1\nline2-local\nline3\n");
        let _ = std::fs::remove_file(repo.0.join("remove.txt"));
        repo.git(&["mv", "move.txt", "moved.txt"]);
        repo.write("moved.txt", "a\nb\nC\nd\ne\nf\n");
        repo.write("untracked.txt", "hello\nworld\n");
        std::fs::write(repo.0.join("bin.dat"), b"\x00\x01\x02").unwrap();

        // 3-dot: merge-base(main, HEAD) vs :local:
        let three = compare_files(&repo.0, "main", LOCAL_REF, true).unwrap();
        assert_eq!(three.resolved_base, base_sha);
        assert_eq!(three.resolved_head, LOCAL_REF);
        assert_eq!(three.commits, 1);
        assert_eq!(three.log.len(), 1);
        assert!(three.files.iter().all(|f| f.path != "main_only.txt"));
        let shared = three.files.iter().find(|f| f.path == "shared.txt").unwrap();
        assert_eq!((shared.status, shared.additions, shared.deletions), ('M', Some(2), Some(1)));
        let removed = three.files.iter().find(|f| f.path == "remove.txt").unwrap();
        assert_eq!(removed.status, 'D');
        let untracked = three.files.iter().find(|f| f.path == "untracked.txt").unwrap();
        assert_eq!((untracked.status, untracked.additions, untracked.deletions), ('A', Some(2), Some(0)));
        let bin = three.files.iter().find(|f| f.path == "bin.dat").unwrap();
        assert_eq!((bin.status, bin.additions, bin.deletions), ('A', None, None));

        // 2-dot: main vs :local: includes main_only.txt as deleted
        let two = compare_files(&repo.0, "main", LOCAL_REF, false).unwrap();
        assert!(two.files.iter().any(|f| f.path == "main_only.txt" && f.status == 'D'));

        // Diffs against :local:
        let d_shared = compare_diff(&repo.0, "main", LOCAL_REF, "shared.txt", None, true).unwrap();
        assert_eq!(d_shared.original, "line1\nline2\n");
        assert_eq!(d_shared.modified, "line1\nline2-local\nline3\n");
        assert!(!d_shared.hunks.is_empty());
        assert!(!d_shared.binary);

        let d_untracked = compare_diff(&repo.0, "main", LOCAL_REF, "untracked.txt", None, true).unwrap();
        assert_eq!(d_untracked.original, "");
        assert_eq!(d_untracked.modified, "hello\nworld\n");
        assert_eq!(d_untracked.hunks.len(), 1);
        assert_eq!((d_untracked.hunks[0].new_start, d_untracked.hunks[0].new_lines), (1, 2));

        let d_bin = compare_diff(&repo.0, "main", LOCAL_REF, "bin.dat", None, true).unwrap();
        assert!(d_bin.binary);
        assert!(d_bin.hunks.is_empty());

        let d_mv = compare_diff(&repo.0, "main", LOCAL_REF, "moved.txt", Some("move.txt"), true).unwrap();
        assert_eq!(d_mv.hunks.len(), 1, "{:?}", d_mv.hunks);

        // Batch against :local:
        let batch = compare_diff_batch(
            &repo.0,
            "main",
            LOCAL_REF,
            &[
                DiffTarget { path: "shared.txt".into(), orig: None },
                DiffTarget { path: "untracked.txt".into(), orig: None },
            ],
            true,
        )
        .unwrap();
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[1].modified, "hello\nworld\n");

        // Reversed: :local: as base, main as head (three_dot normalizes to false)
        let rev = compare_files(&repo.0, LOCAL_REF, "main", true).unwrap();
        assert_eq!(rev.resolved_base, LOCAL_REF);
        assert!(!rev.three_dot);
        let rev_untracked = rev.files.iter().find(|f| f.path == "untracked.txt").unwrap();
        assert_eq!((rev_untracked.status, rev_untracked.additions, rev_untracked.deletions), ('D', Some(0), Some(2)));
        assert!(rev.files.iter().any(|f| f.path == "main_only.txt" && f.status == 'A'));
        let d_rev = compare_diff(&repo.0, LOCAL_REF, "main", "shared.txt", None, false).unwrap();
        assert_eq!(d_rev.original, "line1\nline2-local\nline3\n");
        assert_eq!(d_rev.modified, "line1\nline2\n");
        assert!(!d_rev.hunks.is_empty());

        // Same side: :local: vs :local:
        let same = compare_files(&repo.0, LOCAL_REF, LOCAL_REF, true).unwrap();
        assert!(same.files.is_empty());
        assert_eq!(same.commits, 0);

        // Path traversal and intermediate symlink directory escape rejected
        assert!(read_worktree_text(&repo.0, "../escape.txt").is_none());
        let outside = Repo::new("compare_local_outside");
        outside.write("secret.txt", "top secret\n");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside.0, repo.0.join("ext_link")).unwrap();
            assert!(read_worktree_text(&repo.0, "ext_link/secret.txt").is_none());
        }

        // Unborn HEAD (orphan branch): 3-dot returns clear guidance, 2-dot works
        repo.git(&["checkout", "--orphan", "orphan"]);
        let err = compare_files(&repo.0, "main", LOCAL_REF, true).unwrap_err();
        assert!(err.contains("comparación directa"), "{err}");
        let direct = compare_files(&repo.0, "main", LOCAL_REF, false).unwrap();
        assert!(!direct.files.is_empty());
    }
}
