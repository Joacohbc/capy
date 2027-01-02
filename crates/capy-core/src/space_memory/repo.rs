//! The git repository behind the memory of a Space. Only capy's own identity and settings are used:
//! not the user's git configuration, hooks or signature. Nothing is ever pushed.

use super::bus::Event;
use crate::exec;
use std::ffi::CString;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

const EMAIL: &str = "capy@localhost";
const LOCK_WAIT: Duration = Duration::from_secs(20);
const GIT_TIME: Duration = Duration::from_secs(15);
const FOLDERS: [&str; 6] = ["memory", super::plans::FOLDER, "decisions", "tasks", "sessions", super::keep::ARCHIVE];
/// Every write leaves whole copies of its files until git packs them together.
const MAX_LOOSE_KIB: u64 = 64 * 1024;
/// What git leaves in its folder while the user is in the middle of something.
const IN_PROGRESS: [&str; 5] = ["MERGE_HEAD", "REVERT_HEAD", "CHERRY_PICK_HEAD", "rebase-merge", "rebase-apply"];

pub struct Repo {
    dir: PathBuf,
    git: PathBuf,
    pub time: Duration,
}

/// Every version of every file stays, and capy deletes none.
const MAX_KIB: u64 = 512 * 1024;
/// The commits of a write that is not finished: what a crash leaves is completed by the next one.
const JOURNAL: &str = ".git/capy-write.json";
const DRAFT: &str = ".git/capy-draft";
/// An earlier version of a file, while it is read.
const EARLIER: &str = ".git/capy-earlier";
const HEAD: &str = ".git/HEAD";
const MAX_HEAD: usize = 4096;
const MAX_CONFIG: usize = 64 * 1024;

pub const NO_GIT: &str = "git is not installed, and the memory of the Space needs it";
pub const BUSY: &str = "the user is in the middle of a git operation in the memory of the Space, and it must end first";
pub const OLD_COMMIT: &str = "the user has an old commit checked out in the memory of the Space, which must be on a branch";
pub const LOCKED: &str = "the memory of the Space is in use";
pub const TOO_LARGE: &str = "the history of the memory is too large, and the user has to shorten it";
pub const SLOW: &str = "git took too long in the memory of the Space";
pub const FOREIGN: &str = "the git configuration of the memory of the Space has settings that could run programs";
pub const NESTED: &str = "there is another git repository inside the memory of the Space, and the user has to take it out";
pub const NOT_PLAIN: &str = "not a regular file or folder";

/// What the user may set in that repository. Anything else could name a program, and an agent may have written it.
const SETTINGS: [&str; 10] = ["user.", "remote.", "branch.", "color.", "alias.", "push.", "pull.", "fetch.", "init.", "advice."];
const CORE_SETTINGS: [&str; 6] = ["core.repositoryformatversion", "core.filemode", "core.bare", "core.logallrefupdates", "core.symlinks", "core.ignorecase"];

/// A file that a write changed: what it said and what it says. None: it does not exist.
struct Written {
    file: String,
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}

/// To put the files back if their commit fails.
#[derive(Default)]
pub struct Undo(Vec<Written>);

/// Files that go together in a commit, and its message.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Commit {
    message: String,
    /// With a mark of what each one will say: after a crash, the user may have changed it.
    files: Vec<(String, Option<u64>)>,
}

impl Commit {
    pub fn new<'a>(message: &str, files: impl Iterator<Item = (&'a str, Option<&'a [u8]>)>) -> Self {
        Self { message: message.into(), files: files.map(|(file, bytes)| (file.into(), bytes.map(mark_of))).collect() }
    }
}

pub fn mark_of(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// A file of a folder, without its extension.
#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub changed: SystemTime,
    pub bytes: u64,
}

impl Repo {
    pub fn new(dir: PathBuf, git: PathBuf) -> Self {
        Self { dir, git, time: GIT_TIME }
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.dir.join(file)
    }

    /// One writer at a time, of any process, until the file is dropped.
    pub fn lock(&self) -> Result<File, String> {
        let failed = |e: io::Error| format!("could not lock the memory of the Space: {e}");
        self.make_root()?;
        let path = self.beside("lock");
        let file = OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(path).map_err(failed)?;
        let start = Instant::now();
        // SAFETY: `file` owns a valid descriptor; closing it releases the lock.
        while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let e = io::Error::last_os_error();
            if e.kind() != ErrorKind::WouldBlock {
                return Err(failed(e));
            }
            if start.elapsed() > LOCK_WAIT {
                return Err(LOCKED.into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(file)
    }

    /// The folder of all the memories.
    pub fn make_root(&self) -> Result<(), String> {
        let parent = self.dir.parent().ok_or("the memory of the Space has no folder")?;
        DirBuilder::new().recursive(true).mode(0o700).create(parent).map_err(|e| format!("could not create {}: {e}", parent.display()))
    }

    /// A file of capy about this memory, outside of its repository.
    pub fn beside(&self, name: &str) -> PathBuf {
        let id = self.dir.file_name().unwrap_or_default().to_string_lossy();
        self.dir.with_file_name(format!(".{id}.{name}"))
    }

    /// Whoever writes has the lock of that file.
    pub fn write_beside(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        write_whole(&self.beside(&format!("{name}.draft")), &self.beside(name), bytes)
    }

    /// Tells the windows and the agents that wait that something changed. The file says nothing: its
    /// change is the event, which reaches every process.
    pub fn announce(&self) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let draft = self.beside(&format!("changed.{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = write_whole(&draft, &self.beside("changed"), b"");
    }

    /// Is another one after each [`Self::announce`].
    pub fn signal(&self) -> Option<(u64, SystemTime)> {
        let meta = self.beside("changed").symlink_metadata().ok()?;
        Some((meta.ino(), meta.modified().ok()?))
    }

    pub fn has_commit(&self, commit: &str) -> bool {
        self.git(&["merge-base", "--is-ancestor", commit, "HEAD"]).is_ok()
    }

    /// The last commit, and what the last `max` ones after `since` say, the newest first.
    pub fn log(&self, since: Option<&str>, max: usize) -> Result<(Option<String>, Vec<Event>), String> {
        if self.path(".git").symlink_metadata().is_err() {
            return Ok((None, vec![]));
        }
        self.check_safe()?;
        let Ok(head) = self.git(&["rev-parse", "--quiet", "--verify", "HEAD"]) else { return Ok((None, vec![])) };
        let head = head.trim().to_string();
        if since.is_some_and(|since| since.len() != head.len() || !since.bytes().all(|b| b.is_ascii_hexdigit())) {
            return Err("not a commit".into());
        }
        // After a rewrite there is no way from one to the other.
        if let Some(since) = since {
            self.git(&["merge-base", "--is-ancestor", since, &head])?;
        }
        let range = since.map_or(head.clone(), |since| format!("{since}..{head}"));
        let out = self.git(&["log", "--no-show-signature", "--no-notes", "--format=%H%x1f%ct%x1f%ae%x1f%B%x1e", &format!("--max-count={max}"), &range, "--"])?;
        let event = |line: &str| {
            let mut parts = line.trim_start().splitn(4, '\u{1f}');
            let (id, at, email, message) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            Event::of_commit(id, at.parse().ok()?, email == EMAIL, message)
        };
        Ok((Some(head), out.split('\u{1e}').filter_map(event).collect()))
    }

    /// The commits that wrote any of these files, the newest first: when, and which agent.
    pub fn versions(&self, files: &[String], max: usize) -> Result<Vec<(String, u64, Option<String>)>, String> {
        let most = format!("--max-count={max}");
        let mut args = vec!["log", "--no-show-signature", "--no-notes", "--diff-filter=AM", "--no-renames", "--format=%H%x1f%ct%x1f%ae%x1f%B%x1e", &most, "HEAD", "--"];
        args.extend(files.iter().map(String::as_str));
        let out = self.git(&args)?;
        let version = |line: &str| {
            let mut parts = line.trim_start().splitn(4, '\u{1f}');
            let (id, at, email, message) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            Event::of_commit(id, at.parse().ok()?, email == EMAIL, message).map(|event| (event.id, event.at, event.by))
        };
        Ok(out.split('\u{1e}').filter_map(version).collect())
    }

    /// The last commit that removed one of these files, and which one.
    pub fn last_deleted(&self, files: &[String]) -> Result<Option<(String, String)>, String> {
        let mut args = vec!["log", "--no-show-signature", "--diff-filter=D", "--no-renames", "--name-only", "--format=%H", "--max-count=1", "HEAD", "--"];
        args.extend(files.iter().map(String::as_str));
        let out = self.git(&args)?;
        let mut lines = out.lines().filter(|line| !line.is_empty());
        Ok(lines.next().map(String::from).zip(lines.next().map(String::from)))
    }

    /// What a file said in a commit. Whoever asks has the lock. None: it was not there.
    pub fn file_at(&self, commit: &str, file: &str, max: u64) -> Result<Option<Vec<u8>>, String> {
        let what = format!("{commit}:{file}");
        let Ok(size) = self.git(&["cat-file", "-s", &what]) else { return Ok(None) };
        if size.trim().parse::<u64>().map_or(true, |size| size > max) {
            return Err(format!("{file} has more than {} MB", max / 1024 / 1024));
        }
        // Through a file: it may be a note, and the output of git is read as text.
        let path = self.path(EARLIER);
        let failed = |e: io::Error| format!("could not read an earlier version of {file}: {e}");
        let _ = fs::remove_file(&path);
        let out = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(failed)?;
        let mut child = self.command(&["cat-file", "blob", &what]).stdin(Stdio::null()).stdout(out).stderr(Stdio::null()).spawn().map_err(failed)?;
        let start = Instant::now();
        let is_read = loop {
            match child.try_wait().map_err(failed)? {
                Some(status) => break status.success(),
                None if start.elapsed() > self.time => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        };
        let bytes = is_read.then(|| read_plain(&path, max as usize)).transpose();
        let _ = fs::remove_file(&path);
        bytes?.flatten().map(|(bytes, _)| Some(bytes)).ok_or_else(|| format!("{SLOW}: {}", self.dir.display()))
    }

    /// Before running git without [`Self::prepare`]: its folder is no link, and its settings run nothing.
    pub fn check_safe(&self) -> Result<(), String> {
        self.check_git()?;
        check_folder(&self.dir)?;
        check_folder(&self.path(".git"))?;
        self.check_settings()
    }

    pub fn check_git(&self) -> Result<(), String> {
        if self.git.is_file() { Ok(()) } else { Err(NO_GIT.into()) }
    }

    /// Creates the repository when it is missing. True when it is new.
    pub fn prepare(&self) -> Result<bool, String> {
        // Before creating anything: without git there would be a folder and no memory.
        self.check_git()?;
        for folder in std::iter::once(self.dir.clone()).chain(FOLDERS.map(|name| self.path(name))) {
            match DirBuilder::new().mode(0o700).create(&folder) {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(format!("could not create {}: {e}", folder.display())),
                _ => check_folder(&folder)?,
            }
        }
        let git_dir = self.path(".git");
        if git_dir.symlink_metadata().is_ok() {
            check_folder(&git_dir)?;
        }
        self.check_settings()?;
        self.check_nested()?;
        // Before git, which would wait for a pipe.
        if self.head()?.is_none() {
            self.git(&["init", "--quiet", "--template="])?;
        }
        // A conflict of `git stash pop` leaves none of those files.
        if IN_PROGRESS.iter().any(|name| git_dir.join(name).exists()) || !self.git(&["ls-files", "--unmerged"])?.is_empty() {
            return Err(format!("{BUSY}: {}", self.dir.display()));
        }
        if !self.head()?.unwrap_or_default().starts_with("ref: ") {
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
        self.start(&[])?;
        let saved = self.git(&["add", "--all"]).and_then(|_| self.commit("Changes made outside of capy"));
        self.finish();
        saved
    }

    /// Before the first file of a write.
    pub fn start(&self, commits: &[Commit]) -> Result<(), String> {
        let journal = serde_json::to_vec(commits).unwrap_or_default();
        self.write_own(JOURNAL, &journal)
    }

    /// A file of capy next to git's.
    fn write_own(&self, file: &str, bytes: &[u8]) -> Result<(), String> {
        write_whole(&self.path(DRAFT), &self.path(file), bytes)
    }

    fn head(&self) -> Result<Option<String>, String> {
        Ok(read_plain(&self.path(HEAD), MAX_HEAD)?.map(|(bytes, _)| String::from_utf8_lossy(&bytes).into_owned()))
    }

    fn check_settings(&self) -> Result<(), String> {
        // With it git would obey the settings of another folder.
        let elsewhere = self.path(".git/commondir");
        if elsewhere.symlink_metadata().is_ok() {
            return Err(format!("{FOREIGN}: {}", elsewhere.display()));
        }
        let config = self.path(".git/config");
        match read_plain(&config, MAX_CONFIG)? {
            None => return Ok(()),
            // The list of a large one is cut, and what is left out would not be seen.
            Some((_, true)) => return Err(format!("{FOREIGN}, or too many: {}", config.display())),
            Some(_) => {}
        }
        // From outside of the repository git only lists them: it neither obeys nor includes anything.
        let mut cmd = self.command(&["config", "--file", &config.to_string_lossy(), "--list", "--name-only", "-z"]);
        cmd.env_remove("GIT_DIR").env_remove("GIT_WORK_TREE").current_dir("/");
        let names = self.run(cmd)?;
        if names.len() >= exec::MAX_STDOUT {
            return Err(format!("{FOREIGN}, or too many: {}", config.display()));
        }
        let is_known = |name: &str| CORE_SETTINGS.contains(&name) || SETTINGS.iter().any(|section| name.starts_with(section));
        match names.split('\0').find(|name| !name.is_empty() && !is_known(name)) {
            Some(name) => Err(format!("{FOREIGN}: {} in {}", super::one_line(name), config.display())),
            None => Ok(()),
        }
    }

    /// Git goes into a repository that is inside another one, and obeys its settings.
    fn check_nested(&self) -> Result<(), String> {
        let start = Instant::now();
        let mut folders = vec![self.dir.clone()];
        while let Some(folder) = folders.pop() {
            let failed = |e: io::Error| format!("could not read {}: {e}", folder.display());
            let entries = match fs::read_dir(&folder) {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                entries => entries.map_err(failed)?,
            };
            for entry in entries {
                let entry = entry.map_err(failed)?;
                let is_git = entry.file_name().eq_ignore_ascii_case(".git");
                if is_git && folder != self.dir {
                    return Err(format!("{NESTED}: {}", folder.display()));
                }
                if !is_git && entry.file_type().map_err(failed)?.is_dir() {
                    folders.push(entry.path());
                }
                if start.elapsed() > self.time {
                    return Err(format!("{SLOW}: {}", self.dir.display()));
                }
            }
        }
        Ok(())
    }

    /// The locks that a git which was stopped leaves.
    fn locks(&self) -> Vec<PathBuf> {
        let head = self.head().ok().flatten().unwrap_or_default();
        let branch = head.trim_end().strip_prefix("ref: ").filter(|name| name.starts_with("refs/heads/") && !name.contains("..")).unwrap_or("HEAD");
        let locks = ["index.lock".into(), "HEAD.lock".into(), format!("{branch}.lock")].map(|name| self.path(".git").join(name));
        locks.into_iter().filter(|lock| lock.symlink_metadata().is_ok()).collect()
    }

    fn finish_interrupted(&self) -> Result<(), String> {
        let Some((journal, _)) = self.read(JOURNAL, 1024 * 1024)? else { return Ok(()) };
        // Of the git that was stopped with its write.
        for lock in self.locks() {
            let _ = fs::remove_file(lock);
        }
        let commits: Vec<Commit> = serde_json::from_slice(&journal).unwrap_or_default();
        for Commit { message, files } in commits {
            let mut done = Vec::new();
            for (file, mark) in &files {
                let now = self.read(file, usize::MAX - 1)?.map(|(bytes, _)| mark_of(&bytes));
                // One that is gone can only be committed if git knew it.
                if now == *mark && (now.is_some() || !self.git(&["ls-files", "--", file])?.is_empty()) {
                    done.push((file.as_str(), *mark));
                }
            }
            if self.commit_files(&done, &message)?.is_some() {
                self.unstage();
            }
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

    /// The regular files of a folder with that extension.
    pub fn list(&self, folder: &str, extension: &str) -> Result<Vec<Entry>, String> {
        let entries = self.folder(folder)?.and_then(|folder| fs::read_dir(folder).ok()).into_iter().flatten().flatten();
        let entry = |found: fs::DirEntry| {
            let name = found.file_name().to_str()?.strip_suffix(extension)?.to_string();
            let meta = found.metadata().ok().filter(|meta| meta.is_file())?;
            Some(Entry { name, changed: meta.modified().ok()?, bytes: meta.len() })
        };
        Ok(entries.filter_map(entry).collect())
    }

    /// A file of the memory, up to `max` bytes, and whether it holds more. Never through a link.
    pub fn read(&self, file: &str, max: usize) -> Result<Option<(Vec<u8>, bool)>, String> {
        let path = self.path(file);
        self.folder(file.rsplit_once('/').map_or("", |(folder, _)| folder))?;
        read_plain(&path, max)
    }

    /// A file of the memory to read by parts. Never through a link.
    pub fn open(&self, file: &str) -> Result<Option<File>, String> {
        self.folder(file.rsplit_once('/').map_or("", |(folder, _)| folder))?;
        open_plain(&self.path(file))
    }

    /// Writes or removes a file as a whole, unless it is already so. False: the user changed it after
    /// [`Self::save_outside_changes`], and what they wrote stays.
    pub fn put(&self, file: &str, bytes: Option<&[u8]>, undo: &mut Undo) -> Result<bool, String> {
        let before = self.read(file, usize::MAX - 1)?.map(|(bytes, _)| bytes);
        if before.as_deref() == bytes {
            return Ok(true);
        }
        // What is about to be replaced has to be in the history.
        if !self.git(&["status", "--porcelain", "--ignored", "--untracked-files=all", "--", file])?.is_empty() {
            return Ok(false);
        }
        let is_written = self.replace(file, before.as_deref(), bytes).map_err(|e| format!("could not write {}: {e}", self.path(file).display()))?;
        if is_written {
            undo.0.push(Written { file: file.into(), before, after: bytes.map(Vec::from) });
        }
        Ok(is_written)
    }

    /// Changes a file in one step, only if it still says `before`. None: no file.
    pub fn replace(&self, file: &str, before: Option<&[u8]>, after: Option<&[u8]>) -> io::Result<bool> {
        // Next to git's own files, so that one left by a crash is not taken for a file of the user.
        let (draft, path) = (self.path(DRAFT), self.path(file));
        let _ = fs::remove_file(&draft);
        if let Some(bytes) = after {
            let mut out = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&draft)?;
            out.write_all(bytes)?;
            out.sync_all()?;
        }
        let says = |path: &Path| read_plain(path, usize::MAX - 1).ok().flatten().map(|(bytes, _)| bytes);
        // Where there was a file, it ends in the draft: there it is seen what was really replaced.
        let (from, to, how) = match (before, after) {
            (None, None) => return Ok(says(&path).is_none()),
            (Some(_), Some(_)) => (&draft, &path, libc::RENAME_EXCHANGE),
            (None, Some(_)) => (&draft, &path, libc::RENAME_NOREPLACE),
            (Some(_), None) => (&path, &draft, libc::RENAME_NOREPLACE),
        };
        let is_done = match rename(from, to, how) {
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
                    fs::rename(from, to)?;
                }
                is_same
            }
            Err(e) => return Err(e),
        };
        let _ = fs::remove_file(&draft);
        Ok(is_done)
    }

    /// Makes the commits of a write. If one fails, its files and the next ones are left as they were.
    /// The same when the user changed a file after [`Self::put`]: then it gives which one.
    pub fn save(&self, mut undo: Undo, commits: &[Commit]) -> Result<Option<String>, String> {
        for Commit { message, files } in commits {
            let is_mine = |written: &Written| files.iter().any(|(file, _)| *file == written.file);
            let changed: Vec<_> = undo.0.iter().filter(|w| is_mine(w)).map(|w| (w.file.as_str(), w.after.as_deref().map(mark_of))).collect();
            let saved = self.commit_files(&changed, message);
            if !matches!(saved, Ok(None)) {
                let saved = saved.map(|file| file.map(String::from));
                self.restore(undo);
                return saved;
            }
            undo.0.retain(|written| !is_mine(written));
        }
        self.finish();
        Ok(None)
    }

    /// Puts back what a write changed, except what the user changed after it.
    pub fn restore(&self, undo: Undo) {
        for Written { file, before, after } in undo.0.iter().rev() {
            let _ = self.replace(file, after.as_deref(), before.as_deref());
        }
        self.unstage();
        self.finish();
    }

    fn unstage(&self) {
        let _ = self.git(&["read-tree", "HEAD"]).or_else(|_| self.git(&["read-tree", "--empty"]));
    }

    /// Files with the mark of what they have to say. Some: one says something else, and there is no commit.
    fn commit_files<'a>(&self, files: &[(&'a str, Option<u64>)], message: &str) -> Result<Option<&'a str>, String> {
        if files.is_empty() {
            return Ok(None);
        }
        let names: Vec<&str> = files.iter().map(|(file, _)| *file).collect();
        self.git(&[&["add", "--force", "--"], names.as_slice()].concat())?;
        // Read after git took them: a change of the user that went in is still there.
        for (file, mark) in files {
            if self.read(file, usize::MAX - 1)?.map(|(bytes, _)| mark_of(&bytes)) != *mark {
                return Ok(Some(file));
            }
        }
        self.commit(message).map(|()| None)
    }

    fn commit(&self, message: &str) -> Result<(), String> {
        // It fails when there is something to commit.
        if self.git(&["diff", "--cached", "--quiet"]).is_ok() {
            return Ok(());
        }
        self.git(&["commit", "--quiet", "--cleanup=whitespace", "-m", message]).map(drop)
    }

    /// The highest number that was given in a folder, also to a file that is gone.
    pub fn last_given(&self, folder: &str) -> Result<u64, String> {
        let noted = read_plain(&self.path(&last_file(folder)), 32)?;
        Ok(noted.and_then(|(bytes, _)| String::from_utf8(bytes).ok()?.trim().parse().ok()).unwrap_or(0))
    }

    pub fn note_given(&self, folder: &str, number: u64) -> Result<(), String> {
        self.write_own(&last_file(folder), number.to_string().as_bytes())
    }

    fn check_size(&self) -> Result<(), String> {
        let counted = self.git(&["count-objects", "-v"])?;
        let kib = |name: &str| counted.lines().find_map(|line| line.strip_prefix(name)?.parse::<u64>().ok()).unwrap_or(0);
        let loose = kib("size: ");
        if loose >= MAX_LOOSE_KIB {
            self.pack();
        }
        if loose + kib("size-pack: ") > MAX_KIB {
            return Err(format!("{TOO_LARGE} to less than {} MB: {}", MAX_KIB / 1024, self.dir.display()));
        }
        Ok(())
    }

    fn pack(&self) {
        let mut gc = self.command(&["-c", "pack.threads=1", "gc", "--quiet"]);
        // Nobody waits for it, and git lets only one run.
        let _ = std::thread::Builder::new().name("capy-memory-gc".into()).spawn(move || gc.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status());
    }

    fn git(&self, args: &[&str]) -> Result<String, String> {
        self.run(self.command(args))
    }

    fn run(&self, mut cmd: Command) -> Result<String, String> {
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let before = self.locks();
        let out = exec::capture(cmd, "git", self.time).map_err(|_| {
            // Whoever stops git has to tidy up. Those of before are of the user.
            for lock in self.locks().iter().filter(|lock| !before.contains(lock)) {
                let _ = fs::remove_file(lock);
            }
            format!("{SLOW}, or could not run: {}", self.dir.display())
        })?;
        if out.code == Some(0) {
            return Ok(out.stdout);
        }
        Err(format!("git failed in {}: {}", self.dir.display(), out.stderr.trim()))
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.git);
        crate::env::scrub_agent_markers(&mut cmd);
        if self.dir.is_dir() {
            cmd.current_dir(&self.dir);
        }
        super::work::use_only(&mut cmd, &self.path(".git"), &self.dir);
        super::work::stay_here(&mut cmd);
        // Whatever this git prefers: the other formats need settings that are refused, and have other locks.
        cmd.env("GIT_DEFAULT_HASH", "sha1").env("GIT_DEFAULT_REF_FORMAT", "files");
        for who in ["AUTHOR", "COMMITTER"] {
            cmd.env(format!("GIT_{who}_NAME"), "capy").env(format!("GIT_{who}_EMAIL"), EMAIL);
        }
        for setting in ["core.hooksPath=/dev/null", "core.fsmonitor=false", "core.excludesFile=/dev/null", "core.attributesFile=/dev/null", "commit.gpgSign=false", "gc.auto=0", "init.defaultBranch=main"] {
            cmd.args(["-c", setting]);
        }
        cmd.args(args);
        cmd
    }
}

/// In one step. The rename replaces a link instead of following it.
fn write_whole(draft: &Path, path: &Path, bytes: &[u8]) -> Result<(), String> {
    let _ = fs::remove_file(draft);
    let written = OpenOptions::new().write(true).create_new(true).mode(0o600).open(draft).and_then(|mut out| out.write_all(bytes));
    written.and_then(|()| fs::rename(draft, path)).map_err(|e| format!("could not write {}: {e}", path.display()))
}

/// A regular file, never through a link. None if there is none.
pub fn open_plain(path: &Path) -> Result<Option<File>, String> {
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
    Ok(Some(opened))
}

/// A regular file, up to `max` bytes, and whether it holds more. None if there is none.
pub fn read_plain(path: &Path, max: usize) -> Result<Option<(Vec<u8>, bool)>, String> {
    let failed = |e: io::Error| format!("could not read {}: {e}", path.display());
    let Some(opened) = open_plain(path)? else { return Ok(None) };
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
    // The call itself, because the musl of the static builds has no `renameat2`.
    match unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), how) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

fn last_file(folder: &str) -> String {
    format!(".git/capy-last-{folder}")
}

fn not_plain(path: &Path) -> String {
    format!("{} is {NOT_PLAIN}", path.display())
}

fn check_folder(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(format!("{} is {NOT_PLAIN}", path.display())),
        Err(e) => Err(format!("could not read {}: {e}", path.display())),
    }
}
