//! The git repository behind the memory of a Space. Only capy's own identity and settings are used:
//! not the user's git configuration, hooks or signature. Nothing is ever pushed.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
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

/// Files as they were, to put back if their commit fails.
#[derive(Default)]
pub struct Undo(Vec<(String, Option<Vec<u8>>)>);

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
            return Err(format!("the user is in the middle of a git operation in {}: it must end first", self.dir.display()));
        }
        let head = fs::read_to_string(git_dir.join("HEAD")).unwrap_or_default();
        if !head.starts_with("ref: ") {
            return Err(format!("the user has an old commit checked out in {}: that repository must be on a branch", self.dir.display()));
        }
        Ok(self.git(&["rev-parse", "--quiet", "--verify", "HEAD"]).is_err())
    }

    /// Commits what the user changed by hand, apart from what comes next.
    pub fn save_outside_changes(&self) -> Result<(), String> {
        if self.git(&["status", "--porcelain", "--untracked-files=all"])?.is_empty() {
            return Ok(());
        }
        self.git(&["add", "--all"])?;
        self.commit("Changes made outside of capy")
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
        let failed = |e: io::Error| format!("could not read {}: {e}", path.display());
        // Without waiting: a pipe has no end.
        let opened = match OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(&path) {
            Ok(opened) => opened,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) if e.raw_os_error() == Some(libc::ELOOP) => return Err(not_plain(&path)),
            Err(e) => return Err(failed(e)),
        };
        if !opened.metadata().map_err(failed)?.is_file() {
            return Err(not_plain(&path));
        }
        let mut bytes = Vec::new();
        opened.take(max as u64 + 1).read_to_end(&mut bytes).map_err(failed)?;
        let is_cut = bytes.len() > max;
        bytes.truncate(max);
        Ok(Some((bytes, is_cut)))
    }

    /// Writes a file as a whole, unless it already says that.
    pub fn put(&self, file: &str, bytes: &[u8], undo: &mut Undo) -> Result<(), String> {
        let before = self.read(file, usize::MAX - 1)?.map(|(bytes, _)| bytes);
        if before.as_deref() == Some(bytes) {
            return Ok(());
        }
        undo.0.push((file.into(), before));
        self.replace(file, bytes).map_err(|e| format!("could not write {}: {e}", self.path(file).display()))
    }

    fn replace(&self, file: &str, bytes: &[u8]) -> io::Result<()> {
        // Next to git's own files, so that one left by a crash is not taken for a file of the user.
        let draft = self.path(".git/capy-draft");
        let _ = fs::remove_file(&draft);
        let mut out = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&draft)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        fs::rename(&draft, self.path(file))
    }

    /// Commits the files of `undo`, or leaves them as they were.
    pub fn save(&self, undo: Undo, message: &str) -> Result<(), String> {
        if undo.0.is_empty() {
            return Ok(());
        }
        let files = || undo.0.iter().map(|(file, _)| file.as_str());
        let add: Vec<&str> = ["add", "--force", "--"].into_iter().chain(files()).collect();
        let saved = self.git(&add).and_then(|_| self.commit(message));
        if saved.is_err() {
            self.restore(undo);
        } else {
            self.pack_if_large();
        }
        saved
    }

    pub fn restore(&self, undo: Undo) {
        // The same file may have been written twice: its first copy goes last.
        for (file, before) in undo.0.iter().rev() {
            let _ = match before {
                Some(bytes) => self.replace(file, bytes),
                None => fs::remove_file(self.path(file)),
            };
        }
        let _ = self.git(&["read-tree", "HEAD"]).or_else(|_| self.git(&["read-tree", "--empty"]));
    }

    fn commit(&self, message: &str) -> Result<(), String> {
        self.git_with(&["commit", "--quiet", "--cleanup=whitespace", "--file=-"], message).map(drop)
    }

    fn pack_if_large(&self) {
        let counted = self.git(&["count-objects", "-v"]).unwrap_or_default();
        let loose = counted.lines().find_map(|line| line.strip_prefix("size: ")?.parse::<u64>().ok());
        if loose.is_none_or(|kib| kib < MAX_LOOSE_KIB) {
            return;
        }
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
        for (key, _) in std::env::vars_os().filter(|(key, _)| key.to_string_lossy().starts_with("GIT_")) {
            cmd.env_remove(key);
        }
        crate::env::scrub_agent_markers(&mut cmd);
        if self.dir.is_dir() {
            cmd.current_dir(&self.dir);
        }
        // Said explicitly, so that git never looks for a repository in the folders above.
        cmd.env("GIT_DIR", self.path(".git")).env("GIT_WORK_TREE", &self.dir);
        for (key, value) in [("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_CONFIG_SYSTEM", "/dev/null"), ("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_ATTR_NOSYSTEM", "1"), ("GIT_TERMINAL_PROMPT", "0"), ("LC_ALL", "C")] {
            cmd.env(key, value);
        }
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

pub const NO_GIT: &str = "git is not installed, and the memory of the Space needs it";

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
