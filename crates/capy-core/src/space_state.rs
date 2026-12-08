//! Layout of each Space kept on the machine the Space runs on (`<state>/spaces/<id>.json`), so
//! every client that opens it (another desktop, `capy-web`) sees the same tabs and panels (D41).
//!
//! Each save carries the revision it was based on: a stale one is refused with the current copy
//! so the client merges instead of overwriting another device's changes.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const MAX_SPACE_STATE_BYTES: usize = 1024 * 1024;
/// A file larger than this (the cap plus the envelope) is not read.
const MAX_FILE_BYTES: u64 = MAX_SPACE_STATE_BYTES as u64 + 4096;
/// Spaces listed per host, so a full folder cannot flood a reply or the client's workspace.
pub const MAX_LISTED_SPACES: usize = 256;
/// Files read by one `list`, tombstones included.
const MAX_READ_FILES: usize = 1024;
const MAX_ID_LEN: usize = 64;
/// How long a save waits for another worker's lock before giving up.
const LOCK_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSpace {
    pub id: String,
    pub rev: u64,
    pub saved_unix: u64,
    /// The Space as the UI serialized it; opaque here. Empty for a tombstone.
    pub json: String,
    /// Closed by a client. Kept (instead of removing the file) so revisions only grow: a client
    /// that still has the Space learns it was closed instead of silently recreating it.
    #[serde(default)]
    pub deleted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
/// Externally tagged (`{"saved":{…}}`): postcard has no internally tagged enums.
#[serde(rename_all = "camelCase")]
pub enum SaveOutcome {
    Saved { rev: u64 },
    /// `base_rev` was not the stored revision: someone else saved first.
    Conflict { current: StoredSpace },
}

pub struct SpaceStore {
    dir: PathBuf,
}

impl SpaceStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn load(&self, id: &str) -> Result<Option<StoredSpace>, String> {
        let path = self.path(id)?;
        match fs::metadata(&path) {
            Ok(meta) if meta.len() > MAX_FILE_BYTES => {
                let _ = fs::rename(&path, path.with_extension("json.bak"));
                return Ok(None);
            }
            _ => {}
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("no se pudo leer el estado del Space: {e}")),
        };
        match serde_json::from_str::<StoredSpace>(&text) {
            Ok(stored) if stored.id == id => Ok(Some(stored)),
            _ => {
                let _ = fs::rename(&path, path.with_extension("json.bak"));
                Ok(None)
            }
        }
    }

    /// Writes `json` as revision `base_rev + 1` when `base_rev` is the stored one (0 = new).
    pub fn save(&self, id: &str, base_rev: u64, json: String) -> Result<SaveOutcome, String> {
        if json.len() > MAX_SPACE_STATE_BYTES {
            return Err(format!("el estado del Space supera {} KB", MAX_SPACE_STATE_BYTES / 1024));
        }
        serde_json::from_str::<serde_json::Value>(&json).map_err(|e| format!("estado del Space inválido: {e}"))?;
        let _guard = self.exclusive()?;
        let current = self.load(id)?;
        let stored_rev = current.as_ref().map_or(0, |c| c.rev);
        if stored_rev != base_rev {
            if let Some(current) = current {
                return Ok(SaveOutcome::Conflict { current });
            }
        }
        let rev = stored_rev + 1;
        self.write(StoredSpace { id: id.to_owned(), rev, saved_unix: now_unix(), json, deleted: false })?;
        Ok(SaveOutcome::Saved { rev })
    }

    fn write(&self, stored: StoredSpace) -> Result<(), String> {
        let bytes = serde_json::to_vec(&stored).map_err(|e| e.to_string())?;
        write_private(&self.path(&stored.id)?, &bytes).map_err(|e| format!("no se pudo guardar el estado del Space: {e}"))
    }

    pub fn list(&self) -> Result<Vec<StoredSpace>, String> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(format!("no se pudo listar los Spaces: {e}")),
        };
        let mut out: Vec<StoredSpace> = entries
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_owned))
            .filter(|id| valid_id(id))
            .take(MAX_READ_FILES)
            .filter_map(|id| self.load(&id).ok().flatten())
            .filter(|s| !s.deleted)
            .take(MAX_LISTED_SPACES)
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    /// Leaves a tombstone one revision above the current copy (see [`StoredSpace::deleted`]).
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let _guard = self.exclusive()?;
        let current = self.load(id)?;
        if current.as_ref().is_some_and(|c| c.deleted) {
            return Ok(());
        }
        let rev = current.map_or(0, |c| c.rev) + 1;
        self.write(StoredSpace { id: id.to_owned(), rev, saved_unix: now_unix(), json: String::new(), deleted: true })
    }

    /// Every SSH client runs its own worker process: the revision check and the write must not
    /// interleave across processes, so they run under an advisory `flock` on `<dir>/.lock`.
    /// Never blocks forever: a lock held too long (a stuck worker) fails the save instead.
    fn exclusive(&self) -> Result<fs::File, String> {
        self.prepare_dir().map_err(|e| format!("no se pudo preparar la carpeta de Spaces: {e}"))?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(self.dir.join(".lock"))
            .map_err(|e| format!("no se pudo bloquear el estado del Space: {e}"))?;
        let started = std::time::Instant::now();
        loop {
            // SAFETY: `file` owns a valid descriptor; the lock is released when it is closed.
            if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                return Ok(file);
            }
            let err = io::Error::last_os_error();
            if err.kind() != io::ErrorKind::WouldBlock || started.elapsed() >= LOCK_WAIT {
                return Err(format!("no se pudo bloquear el estado del Space: {err}"));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Layouts name paths and commands: the folder is private to the user (0700, owned by them).
    fn prepare_dir(&self) -> io::Result<()> {
        DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        let meta = fs::symlink_metadata(&self.dir)?;
        // SAFETY: `geteuid` has no preconditions.
        if !meta.is_dir() || meta.uid() != unsafe { libc::geteuid() } {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "la carpeta de Spaces no es del usuario"));
        }
        fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700))
    }

    fn path(&self, id: &str) -> Result<PathBuf, String> {
        if !valid_id(id) {
            return Err(format!("identificador de Space inválido: {id}"));
        }
        Ok(self.dir.join(format!("{id}.json")))
    }
}

/// Temp file (0600) + `fsync` + `rename`, so a crash never leaves a truncated layout.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    let tmp = dir.join(format!(".{}.tmp-{}", path.file_name().and_then(|n| n.to_str()).unwrap_or("space"), std::process::id()));
    {
        let mut file = OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID_LEN && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn store(name: &str) -> (SpaceStore, Dir) {
        let dir = std::env::temp_dir().join(format!("capy-spaces-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        (SpaceStore::new(dir.clone()), Dir(dir))
    }

    #[test]
    fn invalid_ids_are_rejected() {
        let (s, _d) = store("ids");
        for id in ["", "../x", "a/b", "a.b", &"x".repeat(65)] {
            assert!(s.save(id, 0, "{}".into()).is_err(), "{id:?}");
            assert!(s.load(id).is_err(), "{id:?}");
        }
        assert!(valid_id("w-mabc12-3_z"));
    }

    #[test]
    fn save_then_load_round_trips_and_bumps_the_revision() {
        let (s, _d) = store("roundtrip");
        assert_eq!(s.load("w-1").unwrap(), None);
        assert_eq!(s.save("w-1", 0, r#"{"a":1}"#.into()).unwrap(), SaveOutcome::Saved { rev: 1 });
        assert_eq!(s.save("w-1", 1, r#"{"a":2}"#.into()).unwrap(), SaveOutcome::Saved { rev: 2 });
        let stored = s.load("w-1").unwrap().unwrap();
        assert_eq!((stored.rev, stored.json.as_str()), (2, r#"{"a":2}"#));
    }

    #[test]
    fn a_stale_base_revision_returns_the_current_copy() {
        let (s, _d) = store("conflict");
        s.save("w-1", 0, r#"{"from":"a"}"#.into()).unwrap();
        s.save("w-1", 1, r#"{"from":"b"}"#.into()).unwrap();
        match s.save("w-1", 1, r#"{"from":"a2"}"#.into()).unwrap() {
            SaveOutcome::Conflict { current } => assert_eq!((current.rev, current.json.as_str()), (2, r#"{"from":"b"}"#)),
            other => panic!("expected conflict, got {other:?}"),
        }
        assert_eq!(s.load("w-1").unwrap().unwrap().json, r#"{"from":"b"}"#, "the newer copy is untouched");
    }

    #[test]
    fn oversized_or_invalid_json_is_not_written() {
        let (s, _d) = store("limits");
        let big = format!(r#"{{"x":"{}"}}"#, "a".repeat(MAX_SPACE_STATE_BYTES));
        assert!(s.save("w-1", 0, big).is_err());
        assert!(s.save("w-1", 0, "not json".into()).is_err());
        assert_eq!(s.load("w-1").unwrap(), None);
    }

    #[test]
    fn a_corrupt_file_is_moved_aside() {
        let (s, d) = store("corrupt");
        fs::create_dir_all(&d.0).unwrap();
        fs::write(d.0.join("w-1.json"), "{broken").unwrap();
        assert_eq!(s.load("w-1").unwrap(), None);
        assert!(d.0.join("w-1.json.bak").exists());
    }

    #[test]
    fn files_and_folder_are_private() {
        let (s, d) = store("perms");
        s.save("w-1", 0, "{}".into()).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&d.0), 0o700);
        assert_eq!(mode(&d.0.join("w-1.json")), 0o600);
        assert_eq!(mode(&d.0.join(".lock")), 0o600);
    }

    #[test]
    fn a_held_lock_fails_the_save_instead_of_hanging() {
        let (s, _d) = store("locked");
        let _held = s.exclusive().unwrap();
        let started = std::time::Instant::now();
        assert!(s.save("w-1", 0, "{}".into()).is_err());
        assert!(started.elapsed() < LOCK_WAIT + Duration::from_secs(1));
    }

    #[test]
    fn an_oversized_file_is_not_read() {
        let (s, d) = store("huge");
        fs::create_dir_all(&d.0).unwrap();
        fs::write(d.0.join("w-1.json"), vec![b' '; MAX_FILE_BYTES as usize + 1]).unwrap();
        assert_eq!(s.load("w-1").unwrap(), None);
    }

    #[test]
    fn list_skips_deleted_spaces() {
        let (s, _d) = store("list");
        s.save("w-b", 0, "{}".into()).unwrap();
        s.save("w-a", 0, "{}".into()).unwrap();
        let ids: Vec<_> = s.list().unwrap().into_iter().map(|x| x.id).collect();
        assert_eq!(ids, ["w-a", "w-b"]);
        s.delete("w-a").unwrap();
        s.delete("w-a").unwrap();
        let ids: Vec<_> = s.list().unwrap().into_iter().map(|x| x.id).collect();
        assert_eq!(ids, ["w-b"]);
    }

    #[test]
    fn a_delete_leaves_a_tombstone_so_revisions_keep_growing() {
        let (s, _d) = store("tombstone");
        s.save("w-1", 0, r#"{"v":1}"#.into()).unwrap();
        s.delete("w-1").unwrap();
        let tomb = s.load("w-1").unwrap().unwrap();
        assert!(tomb.deleted);
        assert_eq!(tomb.rev, 2);
        // A client that still has the Space at rev 1 learns it was closed.
        assert!(matches!(s.save("w-1", 1, "{}".into()).unwrap(), SaveOutcome::Conflict { current } if current.deleted));
        // Reopening it on purpose builds on the tombstone.
        assert_eq!(s.save("w-1", 2, "{}".into()).unwrap(), SaveOutcome::Saved { rev: 3 });
        assert!(!s.load("w-1").unwrap().unwrap().deleted);
    }
}
