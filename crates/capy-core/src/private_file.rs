//! A file of capy that only the user can read and that several processes change: one writer at a
//! time, and never half written.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOCK_WAIT: Duration = Duration::from_secs(2);

pub struct PrivateFile {
    dir: PathBuf,
    name: &'static str,
    /// What the user reads in an error: "la lista de dispositivos".
    what: &'static str,
    max_bytes: u64,
}

/// What changes when a file does.
#[derive(Clone, Copy, PartialEq)]
pub struct Stamp([i64; 7]);

fn not_a_folder(path: &Path) -> String {
    format!("{} no es una carpeta: capy no sigue enlaces ahí", path.display())
}

impl PrivateFile {
    /// `dir` is only for this file and its lock.
    pub fn new(dir: PathBuf, name: &'static str, what: &'static str, max_bytes: u64) -> Self {
        Self { dir, name, what, max_bytes }
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(self.name)
    }

    /// What changes when the file does. It exists after this call.
    pub fn folder(&self) -> Result<&Path, String> {
        DirBuilder::new().recursive(true).mode(0o700).create(&self.dir).map_err(|e| self.failed(&e))?;
        let meta = fs::symlink_metadata(&self.dir).map_err(|e| self.failed(&e))?;
        if !meta.is_dir() {
            return Err(not_a_folder(&self.dir));
        }
        if meta.permissions().mode() & 0o777 != 0o700 {
            fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700)).map_err(|e| self.failed(&e))?;
        }
        Ok(&self.dir)
    }

    /// Another one after each change, to know without reading the file whether it is the same. None: there is none.
    pub fn stamp(&self) -> Option<Stamp> {
        fs::symlink_metadata(&self.dir).ok().filter(|dir| dir.is_dir())?;
        let meta = fs::symlink_metadata(self.path()).ok()?;
        Some(Stamp([meta.dev() as i64, meta.ino() as i64, meta.ctime(), meta.ctime_nsec(), meta.mtime(), meta.mtime_nsec(), meta.size() as i64]))
    }

    /// None: there is no file.
    pub fn read(&self) -> Result<Option<String>, String> {
        if fs::symlink_metadata(&self.dir).is_ok_and(|meta| !meta.is_dir()) {
            return Err(not_a_folder(&self.dir));
        }
        let file = match OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(self.path()) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            file => file.map_err(|e| self.failed(&e))?,
        };
        let mut bytes = vec![];
        file.take(self.max_bytes + 1).read_to_end(&mut bytes).map_err(|e| self.failed(&e))?;
        // What is not text is broken for who reads it, as any other damage: never a guess of what it said.
        Ok(Some(String::from_utf8(bytes).unwrap_or_default()))
    }

    /// Only with the turn of [`Self::lock`].
    pub fn write(&self, text: &[u8]) -> Result<(), String> {
        let prefix = format!(".{}.", self.name);
        // Of a capy that was ended while it wrote: nobody else writes now.
        let is_draft = |entry: &fs::DirEntry| entry.file_name().to_str().is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".tmp"));
        for entry in fs::read_dir(&self.dir).into_iter().flatten().flatten().filter(is_draft) {
            let _ = fs::remove_file(entry.path());
        }
        let draft = self.dir.join(format!("{prefix}{}.tmp", random_hex(4)?));
        let saved = (|| {
            let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&draft)?;
            file.write_all(text)?;
            file.sync_all()?;
            fs::rename(&draft, self.path())
        })();
        if saved.is_err() {
            let _ = fs::remove_file(&draft);
        }
        saved.map_err(|e| self.failed(&e))
    }

    /// One writer at a time, of any process, until the file is dropped.
    pub fn lock(&self) -> Result<File, String> {
        let start = Instant::now();
        loop {
            let path = self.folder()?.join(".lock");
            let file = OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(&path).map_err(|e| self.failed(&e))?;
            // SAFETY: `file` owns a valid descriptor; closing it releases the lock.
            while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                let e = io::Error::last_os_error();
                if e.kind() != ErrorKind::WouldBlock || start.elapsed() > LOCK_WAIT {
                    return Err(self.failed(&e));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            // The user may have deleted the folder meanwhile: then others wait for another file.
            let own = file.metadata().map_err(|e| self.failed(&e))?.ino();
            if fs::symlink_metadata(&path).is_ok_and(|now| now.ino() == own) {
                return Ok(file);
            }
            if start.elapsed() > LOCK_WAIT {
                return Err(format!("no se pudo usar {}: su carpeta cambia todo el tiempo", self.what));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn failed(&self, e: &io::Error) -> String {
        format!("no se pudo usar {}: {e}", self.what)
    }
}

pub fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    File::open("/dev/urandom").and_then(|mut source| source.read_exact(&mut bytes)).map_err(|e| e.to_string())?;
    Ok(bytes)
}

pub fn random_hex(bytes: usize) -> Result<String, String> {
    let mut buffer = vec![0; bytes];
    File::open("/dev/urandom").and_then(|mut source| source.read_exact(&mut buffer)).map_err(|e| e.to_string())?;
    Ok(hex(&buffer))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_ended_writer_left_goes_with_the_next_write() {
        let dir = std::env::temp_dir().join(format!("capy-private-{}", std::process::id()));
        let file = PrivateFile::new(dir.clone(), "list.json", "la lista", 1000);
        let _turn = file.lock().unwrap();
        fs::write(dir.join(".list.json.0a1b.tmp"), "half").unwrap();
        fs::write(dir.join(".other.tmp"), "not its own").unwrap();
        file.write(b"new").unwrap();
        let mut names: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|entry| entry.file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, [".lock", ".other.tmp", "list.json"]);
        assert_eq!(file.read().unwrap().as_deref(), Some("new"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
