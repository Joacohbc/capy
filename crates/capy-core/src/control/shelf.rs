//! Files capy writes for agents in a folder of its own, like the context of a question. Only the
//! newest ones are kept, and a mark next to a file lets one window act on it once.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MARK: &str = "sent";
/// No write takes this long.
const DRAFT_AGE: Duration = Duration::from_secs(60);

pub struct Shelf {
    folder: PathBuf,
    /// Of the files of each entry; every entry has the first one.
    extensions: &'static [&'static str],
    keep: usize,
}

impl Shelf {
    pub fn new(folder: PathBuf, extensions: &'static [&'static str], keep: usize) -> Self {
        Self { folder, extensions, keep }
    }

    /// The questions of `ask`.
    pub fn questions() -> Self {
        Self::new(crate::state::state_dir().join("agent-questions"), &["md"], 200)
    }

    /// The boards of `board`: its Markdown and its HTML.
    pub fn boards() -> Self {
        Self::new(crate::state::state_dir().join("agent-boards"), &["md", "html"], 100)
    }

    /// Writes the files of a new entry, one text per extension, and returns its id. Call `prune` once it is in use.
    pub fn add(&self, texts: &[&str]) -> io::Result<String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        DirBuilder::new().recursive(true).mode(0o700).create(&self.folder)?;
        let millis = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        // Sorted by name they are sorted by age.
        let id = format!("{millis:013}-{:08x}-{}", NEXT.fetch_add(1, Ordering::Relaxed), std::process::id());
        for (extension, text) in self.extensions.iter().zip(texts) {
            let write = || OpenOptions::new().write(true).create_new(true).mode(0o600).open(self.file(&id, extension)?)?.write_all(text.as_bytes());
            write().inspect_err(|_| self.remove(&id))?;
        }
        Ok(id)
    }

    /// Changes files of an entry that is still kept: none, unless all of them could be written.
    pub fn replace(&self, id: &str, texts: &[(&str, &str)]) -> io::Result<()> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        if !self.file(id, self.extensions[0])?.exists() {
            return Err(ErrorKind::NotFound.into());
        }
        let turn = NEXT.fetch_add(1, Ordering::Relaxed);
        let draft = |extension: &str| self.folder.join(format!(".{id}.{extension}-{}-{turn}", std::process::id()));
        let write = || {
            for (extension, text) in texts {
                OpenOptions::new().write(true).create_new(true).mode(0o600).open(draft(extension))?.write_all(text.as_bytes())?;
            }
            texts.iter().try_for_each(|(extension, _)| fs::rename(draft(extension), self.file(id, extension)?))
        };
        write().inspect_err(|_| texts.iter().for_each(|(extension, _)| drop(fs::remove_file(draft(extension)))))
    }

    pub fn path(&self, id: &str, extension: &str) -> io::Result<PathBuf> {
        self.file(id, extension)
    }

    pub fn remove(&self, id: &str) {
        for extension in self.extensions.iter().chain(&[MARK]) {
            let _ = self.file(id, extension).and_then(fs::remove_file);
        }
    }

    /// Like `remove`, and tells if a file stayed. One that was already gone is fine.
    pub fn delete(&self, id: &str) -> io::Result<()> {
        for extension in self.extensions.iter().chain(&[MARK]) {
            fs::remove_file(self.file(id, extension)?).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) })?;
        }
        Ok(())
    }

    /// Takes the turn to act on `id`: false when it was already taken, by this window or another.
    pub fn claim(&self, id: &str) -> io::Result<bool> {
        DirBuilder::new().recursive(true).mode(0o700).create(&self.folder)?;
        match OpenOptions::new().write(true).create_new(true).mode(0o600).open(self.file(id, MARK)?) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Whether someone has the turn of `id`, without taking it.
    pub fn is_claimed(&self, id: &str) -> bool {
        self.file(id, MARK).is_ok_and(|mark| mark.exists())
    }

    /// Holds the taken turn of `id` while the file lives. None: someone is acting on it right now.
    pub fn hold(&self, id: &str) -> io::Result<Option<File>> {
        let mark = OpenOptions::new().write(true).open(self.file(id, MARK)?)?;
        // SAFETY: flock on a descriptor we own.
        if unsafe { libc::flock(mark.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(Some(mark));
        }
        let error = io::Error::last_os_error();
        if error.kind() == ErrorKind::WouldBlock { Ok(None) } else { Err(error) }
    }

    /// Gives the turn back.
    pub fn release(&self, id: &str) {
        let _ = self.file(id, MARK).and_then(fs::remove_file);
    }

    fn file(&self, id: &str, extension: &str) -> io::Result<PathBuf> {
        let is_plain = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if !is_plain {
            return Err(io::Error::new(ErrorKind::InvalidInput, "invalid id"));
        }
        Ok(self.folder.join(format!("{id}.{extension}")))
    }

    /// Removes the oldest entries over the limit, never `newest`, the marks without a file and the drafts of a
    /// change that was cut.
    pub fn prune(&self, newest: &str) {
        let names = || fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|entry| entry.path());
        let is_old = |path: &PathBuf| path.metadata().and_then(|data| data.modified()).is_ok_and(|time| time.elapsed().is_ok_and(|age| age > DRAFT_AGE));
        for draft in names().filter(|path| path.file_name().is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))).filter(is_old) {
            let _ = fs::remove_file(draft);
        }
        let ids_of = |extension: &str| -> Vec<String> {
            names().filter(|path| path.extension().is_some_and(|e| e == extension)).filter_map(|path| Some(path.file_stem()?.to_str()?.to_string())).collect()
        };
        let mut ids = ids_of(self.extensions[0]);
        ids.retain(|id| id != newest);
        ids.sort_unstable();
        let extra = (ids.len() + 1).saturating_sub(self.keep);
        let gone = ids.drain(..extra).collect::<Vec<_>>();
        let marks = ids_of(MARK).into_iter().filter(|id| id != newest && ids.binary_search(id).is_err());
        for id in marks.chain(gone) {
            self.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("capy-shelf-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            Self(folder)
        }
        fn shelf(&self, keep: usize) -> Shelf {
            Shelf::new(self.0.clone(), &["md"], keep)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn files_are_private_and_the_oldest_leave_with_their_mark() {
        let folder = Folder::new("keep");
        let shelf = folder.shelf(200);
        let ids: Vec<String> = (0..200).map(|i| shelf.add(&[&i.to_string()]).unwrap()).collect();
        assert!(shelf.claim(&ids[0]).unwrap());
        assert!(ids.iter().all(|id| shelf.path(id, "md").unwrap().exists()), "200 fit");
        shelf.prune(&ids[199]);
        assert!(shelf.path(&ids[0], "md").unwrap().exists(), "200 fit");
        let last = shelf.add(&["new"]).unwrap();
        fs::write(folder.0.join("0-lost.sent"), "").unwrap();
        shelf.prune(&last);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&folder.0), mode(&shelf.path(&last, "md").unwrap())), (0o700, 0o600));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 200, "the oldest and its mark are gone, and the mark without a file");
        assert!(!shelf.path(&ids[0], "md").unwrap().exists() && shelf.path(&ids[1], "md").unwrap().exists());
    }

    #[test]
    fn a_change_keeps_the_other_file_and_needs_the_entry() {
        let folder = Folder::new("replace");
        let shelf = Shelf::new(folder.0.clone(), &["md", "html"], 5);
        let id = shelf.add(&["text", "live"]).unwrap();
        shelf.replace(&id, &[("html", "new")]).unwrap();
        let read = |extension| fs::read_to_string(shelf.path(&id, extension).unwrap()).unwrap();
        assert_eq!((read("md"), read("html")), ("text".into(), "new".into()));
        assert_eq!(fs::metadata(shelf.path(&id, "html").unwrap()).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(shelf.replace(&id, &[("md", "half"), ("no/html", "x")]).is_err());
        assert_eq!(read("md"), "text", "all or none");
        shelf.remove(&id);
        assert_eq!(shelf.replace(&id, &[("html", "late")]).unwrap_err().kind(), ErrorKind::NotFound);
        assert!(shelf.replace("../a", &[("md", "x")]).is_err());
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0, "no draft is left");
    }

    #[test]
    fn deleting_takes_every_file_of_that_entry_only() {
        let folder = Folder::new("delete");
        let shelf = Shelf::new(folder.0.clone(), &["md", "html"], 5);
        let (one, other) = (shelf.add(&["a", "b"]).unwrap(), shelf.add(&["c", "d"]).unwrap());
        shelf.delete(&one).unwrap();
        shelf.delete(&one).unwrap();
        assert!(!shelf.path(&one, "md").unwrap().exists() && !shelf.path(&one, "html").unwrap().exists());
        assert!(shelf.path(&other, "md").unwrap().exists() && shelf.path(&other, "html").unwrap().exists());
        assert!(shelf.delete("../x").is_err() && shelf.delete("").is_err());
        fs::create_dir(shelf.path(&one, "md").unwrap()).unwrap();
        assert!(shelf.delete(&one).is_err(), "what stays is told");
    }

    #[test]
    fn the_draft_of_a_cut_change_leaves_once_it_is_old() {
        let folder = Folder::new("draft");
        let shelf = folder.shelf(5);
        let id = shelf.add(&["a"]).unwrap();
        let (old, new) = (folder.0.join(".a.md-1-1"), folder.0.join(".a.md-1-2"));
        File::create(&old).unwrap().set_modified(SystemTime::now() - 2 * DRAFT_AGE).unwrap();
        File::create(&new).unwrap();
        shelf.prune(&id);
        assert_eq!((old.exists(), new.exists()), (false, true));
    }

    #[test]
    fn the_new_file_stays_when_the_clock_went_back() {
        let folder = Folder::new("clock");
        let shelf = folder.shelf(1);
        shelf.add(&["a"]).unwrap();
        fs::write(folder.0.join("9999999999999-0-0.md"), "from the future").unwrap();
        let id = shelf.add(&["b"]).unwrap();
        shelf.prune(&id);
        assert_eq!(fs::read_to_string(shelf.path(&id, "md").unwrap()).unwrap(), "b");
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[test]
    fn only_one_of_many_takes_the_turn() {
        let folder = Folder::new("turn");
        let shelf = folder.shelf(5);
        let id = shelf.add(&["q"]).unwrap();
        let winners = || std::thread::scope(|scope| {
            let tries: Vec<_> = (0..20).map(|_| scope.spawn(|| shelf.claim(&id).unwrap())).collect();
            tries.into_iter().map(|t| t.join().unwrap()).filter(|won| *won).count()
        });
        assert!(!shelf.is_claimed(&id), "asking does not take it");
        assert_eq!((winners(), winners()), (1, 0));
        assert!(shelf.is_claimed(&id));
        shelf.release(&id);
        assert!(!shelf.is_claimed(&id));
        assert_eq!(winners(), 1);
    }

    #[test]
    fn a_turn_is_held_by_one_at_a_time() {
        let folder = Folder::new("hold");
        let shelf = folder.shelf(5);
        let id = shelf.add(&["q"]).unwrap();
        assert!(shelf.hold(&id).is_err(), "nobody took it");
        shelf.claim(&id).unwrap();
        let held = shelf.hold(&id).unwrap();
        assert!(held.is_some() && folder.shelf(5).hold(&id).unwrap().is_none());
        drop(held);
        assert!(shelf.hold(&id).unwrap().is_some());
    }

    #[test]
    fn an_id_never_leaves_the_folder() {
        let shelf = Folder::new("id").shelf(5);
        for id in ["", "../a", "a/b", "a.md", "é"] {
            assert!(shelf.path(id, "md").is_err() && shelf.claim(id).is_err(), "{id}");
        }
    }
}
