//! Files capy writes for agents in a folder of its own, like the context of a question. Only the
//! newest ones are kept, and a mark next to a file lets one window act on it once.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MARK: &str = "sent";

pub struct Shelf {
    folder: PathBuf,
    extension: &'static str,
    keep: usize,
}

impl Shelf {
    pub fn new(folder: PathBuf, extension: &'static str, keep: usize) -> Self {
        Self { folder, extension, keep }
    }

    /// The questions of `ask`.
    pub fn questions() -> Self {
        Self::new(crate::state::state_dir().join("agent-questions"), "md", 200)
    }

    /// Writes a new file and removes the oldest ones over the limit. Returns its id.
    pub fn add(&self, text: &str) -> io::Result<String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        DirBuilder::new().recursive(true).mode(0o700).create(&self.folder)?;
        let millis = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        // Sorted by name they are sorted by age.
        let id = format!("{millis:013}-{:08x}-{}", NEXT.fetch_add(1, Ordering::Relaxed), std::process::id());
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(self.file(&id, self.extension)?)?;
        file.write_all(text.as_bytes())?;
        self.prune(&id);
        Ok(id)
    }

    pub fn path(&self, id: &str) -> io::Result<PathBuf> {
        self.file(id, self.extension)
    }

    pub fn remove(&self, id: &str) {
        for extension in [self.extension, MARK] {
            let _ = self.file(id, extension).and_then(fs::remove_file);
        }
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

    fn prune(&self, newest: &str) {
        let id_of = |path: &Path| path.file_stem().and_then(|name| name.to_str()).map(String::from);
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|entry| entry.path());
        let mut ids: Vec<String> = files.filter(|path| path.extension().is_some_and(|e| e == self.extension)).filter_map(|path| id_of(&path)).collect();
        ids.retain(|id| id != newest);
        ids.sort_unstable();
        let extra = (ids.len() + 1).saturating_sub(self.keep);
        for id in &ids[..extra] {
            self.remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("capy-shelf-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            Self(folder)
        }
        fn shelf(&self, keep: usize) -> Shelf {
            Shelf::new(self.0.clone(), "md", keep)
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
        let ids: Vec<String> = (0..200).map(|i| shelf.add(&i.to_string()).unwrap()).collect();
        assert!(shelf.claim(&ids[0]).unwrap());
        assert!(ids.iter().all(|id| shelf.path(id).unwrap().exists()), "200 fit");
        let last = shelf.add("new").unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&folder.0), mode(&shelf.path(&last).unwrap())), (0o700, 0o600));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 200, "the oldest and its mark are gone");
        assert!(!shelf.path(&ids[0]).unwrap().exists() && shelf.path(&ids[1]).unwrap().exists());
    }

    #[test]
    fn the_new_file_stays_when_the_clock_went_back() {
        let folder = Folder::new("clock");
        let shelf = folder.shelf(1);
        shelf.add("a").unwrap();
        fs::write(folder.0.join("9999999999999-0-0.md"), "from the future").unwrap();
        let id = shelf.add("b").unwrap();
        assert_eq!(fs::read_to_string(shelf.path(&id).unwrap()).unwrap(), "b");
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[test]
    fn only_one_of_many_takes_the_turn() {
        let folder = Folder::new("turn");
        let shelf = folder.shelf(5);
        let id = shelf.add("q").unwrap();
        let winners = || std::thread::scope(|scope| {
            let tries: Vec<_> = (0..20).map(|_| scope.spawn(|| shelf.claim(&id).unwrap())).collect();
            tries.into_iter().map(|t| t.join().unwrap()).filter(|won| *won).count()
        });
        assert_eq!((winners(), winners()), (1, 0));
        shelf.release(&id);
        assert_eq!(winners(), 1);
    }

    #[test]
    fn an_id_never_leaves_the_folder() {
        let shelf = Folder::new("id").shelf(5);
        for id in ["", "../a", "a/b", "a.md", "é"] {
            assert!(shelf.path(id).is_err() && shelf.claim(id).is_err(), "{id}");
        }
    }
}
