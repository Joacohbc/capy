//! What an agent left in the repository of the project, for its entry in the memory of the Space.

use super::plain_file;
use crate::exec;
use std::collections::HashSet;
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

pub const MAX_FILES: usize = 50;
const MAX_NAME: usize = 300;
const MAX_REFS: usize = 16 * 1024 * 1024;
/// Of all the parts of an index together.
const MAX_INDEX: usize = 64 * 1024 * 1024;
/// A small object can say that it is huge.
const MAX_DATA: libc::rlim_t = 512 * 1024 * 1024;
/// Parts of an index that git keeps in several files.
const MAX_SHARED: usize = 8;
/// For both commands together.
pub const TIME: Duration = Duration::from_secs(3);
const MAX_WAIT: Duration = Duration::from_secs(6);

#[derive(Debug, Default, PartialEq)]
pub struct Work {
    pub branch: Option<String>,
    pub commit: Option<String>,
    /// Changed and new files, from the root of the repository.
    pub files: Vec<String>,
    /// How many more there are.
    pub more: usize,
}

/// Empty outside of a repository. An agent in a sandbox may have prepared the folder, and git runs
/// programs that a repository configures (filters, `core.fsmonitor`, how to fetch what is missing). So
/// its configuration is never read: branch and commit come from its files, and git compares the
/// folder from a repository of capy's own that borrows the index and the objects.
pub fn work_of(folder: &Path) -> Work {
    // Many agents can end at once, and each git may use up to `MAX_DATA`.
    static ONE: Mutex<()> = Mutex::new(());
    let Some(project) = folder.ancestors().find_map(Project::at) else { return Work::default() };
    let (branch, commit) = project.head();
    // One that makes git wait does not make every other agent wait: then the result goes without files.
    let mut files = match wait_for(&ONE, MAX_WAIT) {
        Some(_turn) => Borrowed::new(&project, commit.as_deref()).map(|borrowed| borrowed.changes(commit.is_some())).unwrap_or_default(),
        None => vec![],
    };
    let more = files.len().saturating_sub(MAX_FILES);
    files.truncate(MAX_FILES);
    let short = |name: String| if name.chars().count() > MAX_NAME { name.chars().take(MAX_NAME).chain(['…']).collect() } else { name };
    Work { branch, commit, files: files.into_iter().map(short).collect(), more }
}

fn wait_for(turn: &Mutex<()>, limit: Duration) -> Option<MutexGuard<'_, ()>> {
    let end = Instant::now() + limit;
    loop {
        match turn.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(TryLockError::WouldBlock) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            Err(TryLockError::WouldBlock) => return None,
        }
    }
}

struct Project {
    root: PathBuf,
    /// Its own folder: another one than `common` in a linked worktree.
    git: PathBuf,
    common: PathBuf,
}

impl Project {
    fn at(root: &Path) -> Option<Self> {
        let entry = root.join(".git");
        let git = if entry.is_dir() { entry } else { root.join(line_of(&entry)?.strip_prefix("gitdir: ")?) };
        let common = line_of(&git.join("commondir")).map_or(git.clone(), |common| git.join(common));
        git.join("HEAD").exists().then(|| Self { root: root.into(), git, common })
    }

    fn head(&self) -> (Option<String>, Option<String>) {
        let Some(head) = line_of(&self.git.join("HEAD")) else { return (None, None) };
        let Some(name) = head.strip_prefix("ref: ") else { return (None, as_commit(&head)) };
        // A name such as `../x` is not one of git's.
        let is_plain = name.starts_with("refs/") && !name.split('/').any(|part| part.is_empty() || part.starts_with('.'));
        let commit = is_plain.then(|| self.commit_of(name)).flatten();
        (name.strip_prefix("refs/heads/").filter(|_| is_plain).map(String::from), commit)
    }

    fn commit_of(&self, name: &str) -> Option<String> {
        if let Some(commit) = line_of(&self.common.join(name)) {
            return as_commit(&commit);
        }
        let packed = plain_file(&self.common.join("packed-refs"), MAX_REFS)?;
        let packed = String::from_utf8_lossy(&packed);
        packed.lines().find_map(|line| line.strip_suffix(name)?.strip_suffix(' ')).and_then(as_commit)
    }
}

fn line_of(path: &Path) -> Option<String> {
    Some(String::from_utf8(plain_file(path, 8192)?).ok()?.trim_end().to_string())
}

fn as_commit(text: &str) -> Option<String> {
    let is_id = matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit());
    is_id.then(|| text.to_string())
}

/// A repository with nothing but a commit, a copy of the index and the way to the objects.
struct Borrowed<'a> {
    dir: PathBuf,
    root: &'a Path,
}

impl<'a> Borrowed<'a> {
    fn new(project: &'a Project, commit: Option<&str>) -> Option<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("capy-work-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        // Fails when it exists: someone else may have made it.
        DirBuilder::new().mode(0o700).create(&dir).ok()?;
        let borrowed = Self { dir, root: &project.root };
        let format = if commit.is_some_and(|id| id.len() == 64) { "1\n[extensions]\n\tobjectFormat = sha256" } else { "0" };
        let objects = fs::canonicalize(project.common.join("objects")).ok()?;
        let write = |name: &str, bytes: &[u8]| {
            let path = borrowed.dir.join(name);
            fs::create_dir_all(path.parent()?).and_then(|()| fs::write(path, bytes)).ok()
        };
        write("HEAD", commit.unwrap_or("ref: refs/heads/none").as_bytes())?;
        write("config", format!("[core]\n\trepositoryFormatVersion = {format}\n").as_bytes())?;
        borrowed.copy_index(&project.git)?;
        write("refs/none", b"")?;
        write("objects/info/alternates", format!("{}\n", objects.to_str().filter(|path| !path.contains('\n'))?).as_bytes())?;
        let ignored = [plain_file(&project.common.join("info/exclude"), MAX_REFS), ignored_everywhere()].map(Option::unwrap_or_default);
        write("info/exclude", &ignored.join(&b'\n'))?;
        Some(borrowed)
    }

    fn copy_index(&self, git: &Path) -> Option<()> {
        let index = git.join("index");
        if index.symlink_metadata().is_err() {
            return Some(());
        }
        let shared = fs::read_dir(git).into_iter().flatten().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with("sharedindex."));
        let mut left = MAX_INDEX;
        for from in std::iter::once(index).chain(shared.map(|entry| entry.path()).take(MAX_SHARED)) {
            let bytes = plain_file(&from, left).filter(|bytes| bytes.starts_with(b"DIRC"))?;
            left -= bytes.len();
            let to = self.dir.join(from.file_name()?);
            fs::write(&to, bytes).ok()?;
            // Git looks inside the files that changed when their index did: their dates do not tell.
            let written = fs::metadata(&from).and_then(|meta| meta.modified()).ok()?;
            fs::File::options().write(true).open(&to).and_then(|file| file.set_modified(written)).ok()?;
        }
        Some(())
    }

    fn changes(&self, has_commit: bool) -> Vec<String> {
        let end = Instant::now() + TIME;
        let mut files = if !has_commit { vec![] } else { self.names(&["diff", "--name-only", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", "-z", "HEAD", "--"], end) };
        files.extend(self.names(&["ls-files", "--others", "--exclude-standard", "-z"], end));
        // One that was only taken out of the index is in both lists.
        let mut seen = HashSet::new();
        files.retain(|file| seen.insert(file.clone()));
        files
    }

    fn names(&self, args: &[&str], end: Instant) -> Vec<String> {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let Some(git) = exec::resolve_program("git") else { return vec![] };
        let mut cmd = exec::command(&git, &args);
        use_only(&mut cmd, &self.dir, self.root);
        stay_here(&mut cmd);
        cmd.current_dir(self.root);
        // SAFETY: only makes a system call, which is allowed between fork and exec.
        unsafe {
            cmd.pre_exec(|| match libc::setrlimit(libc::RLIMIT_DATA, &libc::rlimit { rlim_cur: MAX_DATA, rlim_max: MAX_DATA }) {
                0 => Ok(()),
                _ => Err(std::io::Error::last_os_error()),
            });
        }
        let out = exec::capture(cmd, "git", end.saturating_duration_since(Instant::now())).map(|out| out.stdout).unwrap_or_default();
        // Each name ends in a zero: one that does not was cut.
        out.split_inclusive('\0').filter_map(|name| Some(name.strip_suffix('\0')?.to_string())).collect()
    }
}

impl Drop for Borrowed<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// What the user told git to ignore in every project. This configuration is theirs, not the project's.
fn ignored_everywhere() -> Option<Vec<u8>> {
    let args = ["config", "--type=path", "--get", "core.excludesFile"].map(String::from);
    let mut cmd = exec::command(&exec::resolve_program("git")?, &args);
    for (key, _) in std::env::vars_os().filter(|(key, _)| key.to_string_lossy().starts_with("GIT_")) {
        cmd.env_remove(key);
    }
    // From here there is no project, and git joins all the files of the user: `--global` reads only one.
    cmd.current_dir("/");
    let named = exec::capture(cmd, "git", TIME).ok().filter(|out| out.code == Some(0)).map(|out| PathBuf::from(out.stdout.trim_end()));
    let usual = || Some(crate::config::config_dir().parent()?.join("git/ignore"));
    // Theirs may be a link to where they keep their settings.
    plain_file(&fs::canonicalize(named.or_else(usual)?).ok()?, MAX_REFS)
}

/// Runs git on one repository, without looking for another nor reading the configuration of the user.
pub fn use_only(cmd: &mut Command, git_dir: &Path, folder: &Path) {
    for (key, _) in std::env::vars_os().filter(|(key, _)| key.to_string_lossy().starts_with("GIT_")) {
        cmd.env_remove(key);
    }
    cmd.env("GIT_DIR", git_dir).env("GIT_WORK_TREE", folder);
    for (key, value) in [("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_CONFIG_SYSTEM", "/dev/null"), ("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_ATTR_NOSYSTEM", "1"), ("GIT_TERMINAL_PROMPT", "0"), ("LC_ALL", "C")] {
        cmd.env(key, value);
    }
}

/// An object that is missing is not brought from the network, nor with a program.
pub fn stay_here(cmd: &mut Command) {
    cmd.env("GIT_NO_LAZY_FETCH", "1").env("GIT_ALLOW_PROTOCOL", "none");
}
