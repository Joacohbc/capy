//! The git repository behind the memory of a Space. Only capy's own identity and settings are used:
//! not the user's git configuration, hooks or signature. Nothing is ever pushed.

use std::ffi::CString;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LOCK_WAIT: Duration = Duration::from_secs(20);
/// Every write leaves whole copies of its files until git packs them together.
const MAX_LOOSE_KIB: u64 = 64 * 1024;
/// What git leaves in its folder while the user is in the middle of something.
const IN_PROGRESS: [&str; 5] = ["MERGE_HEAD", "REVERT_HEAD", "CHERRY_PICK_HEAD", "rebase-merge", "rebase-apply"];

pub struct Repo {
    dir: PathBuf,
    git: PathBuf,
}

/// Every version of every file stays, and capy deletes none.
const MAX_KIB: u64 = 512 * 1024;
/// The commits of a write that is not finished: what a crash leaves is completed by the next one.
const JOURNAL: &str = ".git/capy-write.json";
const DRAFT: &str = ".git/capy-draft";

pub const NO_GIT: &str = "git is not installed, and the memory of the Space needs it";
pub const BUSY: &str = "the user is in the middle of a git operation in the memory of the Space, and it must end first";
pub const OLD_COMMIT: &str = "the user has an old commit checked out in the memory of the Space, which must be on a branch";

/// A file that a write replaced: what it said and what it says.
struct Written {
    file: String,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

/// To put the files back if their commit fails.
#[derive(Default)]
pub struct Undo(Vec<Written>);

/// Files that go together in a commit, and its message.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Commit {
    pub message: String,
    pub files: Vec<String>,
}

impl Repo {
    pub fn new(dir: PathBuf, git: PathBuf) -> Self {
        Self { dir, git }
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.dir.join(file)
    }

    /// One writer at a time, of any process, until the file is dropped.
    pub fn lock(&self) -> Result<File, String> {
        let failed = |e: io::Error| format!("could not lock the memory of the Space: {e}");
        let (Some(parent), Some(name)) = (self.dir.parent(), self.dir.file_name().and_then(|n| n.to_str())) else {
            return Err("the memory of the Space has no folder".into());
        };
        DirBuilder::new().recursive(true).mode(0o700).create(parent).map_err(failed)?;
        let path = parent.join(format!(".{name}.lock"));
        let file = OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(path).map_err(failed)?;
        let start = Instant::now();
        // SAFETY: `file` owns a valid descriptor; closing it releases the lock.
        while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let e = io::Error::last_os_error();
            if e.kind() != ErrorKind::WouldBlock || start.elapsed() > LOCK_WAIT {
                return Err(failed(e));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(file)
    }

    /// Creates the repository when it is missing. True when it is new.
    pub fn prepare(&self) -> Result<bool, String> {
        // Before creating anything: without git there would be a folder and no memory.
        self.git(&["--version"])?;
        for folder in [self.dir.clone(), self.path("memory")] {
            match DirBuilder::new().mode(0o700).create(&folder) {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(format!("could not create {}: {e}", folder.display())),
                _ => check_folder(&folder)?,
            }
        }
        let git_dir = self.path(".git");
        if git_dir.symlink_metadata().is_ok() {
            check_folder(&git_dir)?;
        }
        if !git_dir.join("HEAD").exists() {
            self.git(&["init", "--quiet", "--template="])?;
        }
        if IN_PROGRESS.iter().any(|name| git_dir.join(name).exists()) {
            return Err(format!("{BUSY}: {}", self.dir.display()));
        }
        let head = fs::read_to_string(git_dir.join("HEAD")).unwrap_or_default();
        if !head.starts_with("ref: ") {
            return Err(format!("{OLD_COMMIT}: {}", self.dir.display()));
        }
        self.finish_interrupted()?;
        self.check_size()?;
        Ok(self.git(&["rev-parse", "--quiet", "--verify", "HEAD"]).is_err())
    }

    /// Commits what the user changed by hand, apart from what comes next. `ignored`: a file that git
    /// would not list, because of a `.gitignore` of the user.
    pub fn save_outside_changes(&self, ignored: Option<&str>) -> Result<(), String> {
        if let Some(file) = ignored.filter(|file| self.path(file).exists()) {
            self.git(&["add", "--force", "--", file])?;
        }
        if self.git(&["status", "--porcelain", "--untracked-files=all"])?.is_empty() {
            return Ok(());
        }
        self.git(&["add", "--all"])?;
        self.commit("Changes made outside of capy")
    }

    /// Before the first file of a write.
    pub fn start(&self, commits: &[Commit]) -> Result<(), String> {
        let journal = serde_json::to_vec(commits).unwrap_or_default();
        fs::write(self.path(JOURNAL), journal).map_err(|e| format!("could not write in {}: {e}", self.dir.display()))
    }

    fn finish_interrupted(&self) -> Result<(), String> {
        let Some((journal, _)) = self.read(JOURNAL, 1024 * 1024)? else { return Ok(()) };
        // Of the git that was stopped with its write.
        let _ = fs::remove_file(self.path(".git/index.lock"));
        let commits: Vec<Commit> = serde_json::from_slice(&journal).unwrap_or_default();
        for Commit { message, files } in commits {
            let files: Vec<&str> = files.iter().map(String::as_str).filter(|file| self.path(file).exists()).collect();
            self.commit_files(&files, &message)?;
        }
        self.finish();
        Ok(())
    }

    fn finish(&self) {
        let _ = fs::remove_file(self.path(JOURNAL));
    }

    /// A folder of the memory, if it exists. Never a link.
    pub fn folder(&self, name: &str) -> Result<Option<PathBuf>, String> {
        let path = self.path(name);
        for folder in [&self.dir, &path].into_iter().filter(|folder| folder.symlink_metadata().is_ok()) {
            // `dir/` with an empty name would follow a link.
            check_folder(folder.components().as_path())?;
        }
        Ok(path.is_dir().then_some(path))
    }

    /// A file of the memory, up to `max` bytes, and whether it holds more. Never through a link.
    pub fn read(&self, file: &str, max: usize) -> Result<Option<(Vec<u8>, bool)>, String> {
        let path = self.path(file);
        self.folder(file.rsplit_once('/').map_or("", |(folder, _)| folder))?;
        read_plain(&path, max)
    }

    /// Writes a file as a whole, unless it already says that. False: the user changed it after
    /// [`Self::save_outside_changes`], and what they wrote stays.
    pub fn put(&self, file: &str, bytes: &[u8], undo: &mut Undo) -> Result<bool, String> {
        let before = self.read(file, usize::MAX - 1)?.map(|(bytes, _)| bytes);
        if before.as_deref() == Some(bytes) {
            return Ok(true);
        }
        // What is about to be replaced has to be in the history.
        if !self.git(&["status", "--porcelain", "--ignored", "--untracked-files=all", "--", file])?.is_empty() {
            return Ok(false);
        }
        let is_written = self.replace(file, before.as_deref(), bytes).map_err(|e| format!("could not write {}: {e}", self.path(file).display()))?;
        if is_written {
            undo.0.push(Written { file: file.into(), before, after: bytes.into() });
        }
        Ok(is_written)
    }

    /// Changes a file in one step, only if it still says `before`.
    pub fn replace(&self, file: &str, before: Option<&[u8]>, bytes: &[u8]) -> io::Result<bool> {
        // Next to git's own files, so that one left by a crash is not taken for a file of the user.
        let (draft, path) = (self.path(DRAFT), self.path(file));
        let _ = fs::remove_file(&draft);
        let mut out = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&draft)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        let says = |path: &Path| read_plain(path, usize::MAX - 1).ok().flatten().map(|(bytes, _)| bytes);
        let how = if before.is_some() { libc::RENAME_EXCHANGE } else { libc::RENAME_NOREPLACE };
        let is_done = match rename(&draft, &path, how) {
            // The two files changed places, so the draft is now what was there.
            Ok(()) if before.is_some() && says(&draft).as_deref() != before => {
                rename(&draft, &path, how)?;
                false
            }
            Ok(()) => true,
            Err(e) if matches!(e.kind(), ErrorKind::AlreadyExists | ErrorKind::NotFound) => false,
            // Not every file system can do it.
            Err(e) if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS)) => {
                let is_same = says(&path).as_deref() == before;
                if is_same {
                    fs::rename(&draft, &path)?;
                }
                is_same
            }
            Err(e) => return Err(e),
        };
        let _ = fs::remove_file(&draft);
        Ok(is_done)
    }

    /// Makes the commits of a write, or leaves its files as they were.
    pub fn save(&self, undo: Undo, commits: &[Commit]) -> Result<(), String> {
        for Commit { message, files } in commits {
            let files: Vec<&str> = files.iter().map(String::as_str).filter(|file| undo.0.iter().any(|w| w.file == *file)).collect();
            if let Err(e) = self.commit_files(&files, message) {
                self.restore(undo);
                return Err(e);
            }
        }
        self.finish();
        Ok(())
    }

    pub fn restore(&self, undo: Undo) {
        for Written { file, before, after } in undo.0.iter().rev() {
            let _ = match before {
                Some(before) => self.replace(file, Some(after), before).map(drop),
                None if matches!(self.read(file, after.len()), Ok(Some((now, false))) if now == *after) => fs::remove_file(self.path(file)),
                None => Ok(()),
            };
        }
        let _ = self.git(&["read-tree", "HEAD"]).or_else(|_| self.git(&["read-tree", "--empty"]));
        self.finish();
    }

    fn commit_files(&self, files: &[&str], message: &str) -> Result<(), String> {
        if files.is_empty() {
            return Ok(());
        }
        self.git(&[&["add", "--force", "--"], files].concat())?;
        // It fails when there is something to commit.
        if self.git(&["diff", "--cached", "--quiet"]).is_ok() { Ok(()) } else { self.commit(message) }
    }

    fn commit(&self, message: &str) -> Result<(), String> {
        self.git_with(&["commit", "--quiet", "--cleanup=whitespace", "--file=-"], message).map(drop)
    }

    fn check_size(&self) -> Result<(), String> {
        let counted = self.git(&["count-objects", "-v"])?;
        let kib = |name: &str| counted.lines().find_map(|line| line.strip_prefix(name)?.parse::<u64>().ok()).unwrap_or(0);
        let loose = kib("size: ");
        if loose >= MAX_LOOSE_KIB {
            self.pack();
        }
        if loose + kib("size-pack: ") > MAX_KIB {
            return Err(format!("the history of the memory takes more than {} MB: the user has to shorten it in {}", MAX_KIB / 1024, self.dir.display()));
        }
        Ok(())
    }

    fn pack(&self) {
        let mut gc = self.command(&["-c", "pack.threads=1", "gc", "--quiet"]);
        // Nobody waits for it, and git lets only one run.
        let _ = std::thread::Builder::new().name("capy-memory-gc".into()).spawn(move || gc.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status());
    }

    fn git(&self, args: &[&str]) -> Result<String, String> {
        self.git_with(args, "")
    }

    fn git_with(&self, args: &[&str], input: &str) -> Result<String, String> {
        let failed = |e: io::Error| match e.kind() {
            ErrorKind::NotFound => NO_GIT.to_string(),
            _ => format!("could not run git: {e}"),
        };
        let mut child = self.command(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(failed)?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }
        let out = child.wait_with_output().map_err(failed)?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        Err(format!("git failed in {}: {}", self.dir.display(), String::from_utf8_lossy(&out.stderr).trim()))
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.git);
        crate::env::scrub_agent_markers(&mut cmd);
        if self.dir.is_dir() {
            cmd.current_dir(&self.dir);
        }
        super::work::use_only(&mut cmd, &self.path(".git"), &self.dir);
        for who in ["AUTHOR", "COMMITTER"] {
            cmd.env(format!("GIT_{who}_NAME"), "capy").env(format!("GIT_{who}_EMAIL"), "capy@localhost");
        }
        for setting in ["core.hooksPath=/dev/null", "core.fsmonitor=false", "core.excludesFile=/dev/null", "core.attributesFile=/dev/null", "commit.gpgSign=false", "gc.auto=0", "init.defaultBranch=main"] {
            cmd.args(["-c", setting]);
        }
        cmd.args(args);
        cmd
    }
}

/// A regular file, up to `max` bytes, and whether it holds more. None if there is none.
pub fn read_plain(path: &Path, max: usize) -> Result<Option<(Vec<u8>, bool)>, String> {
    let failed = |e: io::Error| format!("could not read {}: {e}", path.display());
    // Without waiting: a pipe has no end.
    let opened = match OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path) {
        Ok(opened) => opened,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => return Err(not_plain(path)),
        Err(e) => return Err(failed(e)),
    };
    if !opened.metadata().map_err(failed)?.is_file() {
        return Err(not_plain(path));
    }
    let mut bytes = Vec::new();
    opened.take((max as u64).saturating_add(1)).read_to_end(&mut bytes).map_err(failed)?;
    let is_cut = bytes.len() > max;
    bytes.truncate(max);
    Ok(Some((bytes, is_cut)))
}

fn rename(from: &Path, to: &Path, how: libc::c_uint) -> io::Result<()> {
    let name = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (from, to) = (name(from)?, name(to)?);
    // SAFETY: both are valid strings that end in zero and outlive the call.
    match unsafe { libc::renameat2(libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), how) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

fn not_plain(path: &Path) -> String {
    format!("{} is not a regular file", path.display())
}

fn check_folder(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(format!("{} is not a regular folder", path.display())),
        Err(e) => Err(format!("could not read {}: {e}", path.display())),
    }
}
