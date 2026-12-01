//! Git through the user's `git` CLI, so config, hooks and credentials behave exactly as in a shell.
//! Paths always go after `--` as separate arguments; nothing is interpolated into a shell.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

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

/// Directories to watch for status changes: `.git` plus every non-ignored folder, capped.
pub fn watch_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![root.join(".git")];
    let walker = ignore::WalkBuilder::new(root).hidden(false).filter_entry(|e| e.file_name() != ".git").build();
    for entry in walker.flatten() {
        if dirs.len() >= MAX_WATCHED_DIRS {
            break;
        }
        if entry.file_type().is_some_and(|t| t.is_dir()) {
            dirs.push(entry.into_path());
        }
    }
    dirs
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

#[derive(Debug, Serialize, PartialEq, Eq)]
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

#[derive(Debug, Serialize, Default)]
pub struct Status {
    pub root: String,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub has_head: bool,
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

#[derive(Debug, Serialize)]
pub struct Diff {
    pub original: String,
    pub modified: String,
    pub hunks: Vec<Hunk>,
    pub binary: bool,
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

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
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
    fn untracked_files_go_to_the_trash_only_inside_the_repo() {
        let repo = Repo::new("trash");
        assert!(delete_untracked(&repo.0, &["../escape".into()]).is_err());
    }
}
