//! The browsers that may open this machine with `capy-web` (D75). Each has a token of its own, which
//! is given once and kept here only as a hash. Several processes use the file: the window of capy and
//! each `capy-web`.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::control::is_hidden;

pub const MAX_DEVICES: usize = 20;
const MAX_NAME: usize = 60;
const MAX_ORIGIN: usize = 300;
const MAX_BYTES: u64 = 256 * 1024;
const VERSION: u32 = 1;
const LOCK_WAIT: Duration = Duration::from_secs(2);
const FILE: &str = "devices.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Entry {
    id: String,
    name: String,
    /// SHA-256 of the token. It has 256 random bits: a slow hash would add nothing.
    hash: String,
    /// The only origin it is good for.
    origin: String,
    created: u64,
    seen: u64,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    devices: Vec<Entry>,
}

/// A device as the user sees it, without its hash.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub origin: String,
    /// Seconds since 1970.
    pub created: u64,
    pub seen: u64,
    /// The one that asks.
    pub is_this: bool,
}

/// The token is not printed by mistake: it has no `Debug`.
pub struct Linked {
    pub id: String,
    pub token: String,
}

pub struct Devices {
    dir: PathBuf,
}

/// What changes when a file does.
#[derive(Clone, Copy, PartialEq)]
pub struct Stamp([i64; 7]);

fn not_a_folder(path: &Path) -> String {
    format!("{} no es una carpeta: capy no sigue enlaces ahí", path.display())
}

impl Devices {
    /// `state_dir` is capy's own, the same for every process.
    pub fn new(state_dir: &Path) -> Self {
        Self { dir: state_dir.join("web-devices") }
    }

    /// What changes when one is linked or revoked. It exists after this call.
    pub fn folder(&self) -> Result<&Path, String> {
        DirBuilder::new().recursive(true).mode(0o700).create(&self.dir).map_err(|e| failed(&e))?;
        let meta = fs::symlink_metadata(&self.dir).map_err(|e| failed(&e))?;
        if !meta.is_dir() {
            return Err(not_a_folder(&self.dir));
        }
        if meta.permissions().mode() & 0o777 != 0o700 {
            fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700)).map_err(|e| failed(&e))?;
        }
        Ok(&self.dir)
    }

    pub fn list(&self, this: Option<&str>) -> Result<Vec<Device>, String> {
        let mut devices: Vec<Device> = self
            .read()?
            .into_iter()
            .map(|Entry { id, name, origin, created, seen, .. }| Device { is_this: this == Some(id.as_str()), id, name, origin, created, seen })
            .collect();
        devices.sort_by(|a, b| b.seen.cmp(&a.seen).then_with(|| a.id.cmp(&b.id)));
        Ok(devices)
    }

    pub fn link(&self, name: &str, origin: &str) -> Result<Linked, String> {
        if origin.is_empty() || origin.len() > MAX_ORIGIN {
            return Err("la dirección del navegador no es válida".into());
        }
        let linked = Linked { id: random(8)?, token: random(32)? };
        self.change(|devices| {
            if devices.len() >= MAX_DEVICES {
                return Err(format!("ya hay {MAX_DEVICES} dispositivos vinculados: revoca alguno en Ajustes"));
            }
            let now = now();
            devices.push(Entry { id: linked.id.clone(), name: clean_name(name), hash: hash(&linked.token), origin: origin.into(), created: now, seen: now });
            Ok(true)
        })?;
        Ok(linked)
    }

    /// The device of a token, if it is good for that origin.
    pub fn find(&self, token: &str, origin: &str) -> Result<Option<String>, String> {
        let wanted = hash(token);
        Ok(self.read()?.into_iter().find(|device| device.hash == wanted && device.origin == origin).map(|device| device.id))
    }

    /// Another one after each change, to know without reading the list whether it is the same. None: there is none.
    pub fn stamp(&self) -> Option<Stamp> {
        fs::symlink_metadata(&self.dir).ok().filter(|dir| dir.is_dir())?;
        let meta = fs::symlink_metadata(self.dir.join(FILE)).ok()?;
        Some(Stamp([meta.dev() as i64, meta.ino() as i64, meta.ctime(), meta.ctime_nsec(), meta.mtime(), meta.mtime_nsec(), meta.size() as i64]))
    }

    pub fn ids(&self) -> Result<Vec<String>, String> {
        Ok(self.read()?.into_iter().map(|device| device.id).collect())
    }

    /// It was used now.
    pub fn touch(&self, id: &str) -> Result<(), String> {
        self.change(|devices| Ok(devices.iter_mut().find(|device| device.id == id).map(|device| device.seen = now()).is_some()))
    }

    /// One that is not there is already revoked.
    pub fn revoke(&self, id: &str) -> Result<(), String> {
        self.change(|devices| {
            let before = devices.len();
            devices.retain(|device| device.id != id);
            Ok(devices.len() != before)
        })
    }

    fn read(&self) -> Result<Vec<Entry>, String> {
        if fs::symlink_metadata(&self.dir).is_ok_and(|meta| !meta.is_dir()) {
            return Err(not_a_folder(&self.dir));
        }
        let path = self.dir.join(FILE);
        let file = match OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
            file => file.map_err(|e| failed(&e))?,
        };
        let mut text = String::new();
        file.take(MAX_BYTES + 1).read_to_string(&mut text).map_err(|e| failed(&e))?;
        let stored: Option<Stored> = serde_json::from_str(&text).ok().filter(|stored: &Stored| stored.version == VERSION);
        // Never replaced: it may be of a newer capy, or the user can correct it.
        stored.map(|stored| stored.devices).ok_or_else(|| format!("no se pudo leer la lista de dispositivos ({}): corrige o borra ese archivo", path.display()))
    }

    /// `edit` tells whether there is something to save.
    fn change(&self, edit: impl FnOnce(&mut Vec<Entry>) -> Result<bool, String>) -> Result<(), String> {
        let _turn = self.lock()?;
        let mut devices = self.read()?;
        if !edit(&mut devices)? {
            return Ok(());
        }
        let text = serde_json::to_vec_pretty(&Stored { version: VERSION, devices }).map_err(|e| e.to_string())?;
        self.write(&text).map_err(|e| failed(&e))
    }

    fn write(&self, text: &[u8]) -> io::Result<()> {
        let draft = self.dir.join(format!(".devices.{}.tmp", random(4).map_err(io::Error::other)?));
        let saved = (|| {
            let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&draft)?;
            file.write_all(text)?;
            file.sync_all()?;
            fs::rename(&draft, self.dir.join(FILE))
        })();
        if saved.is_err() {
            let _ = fs::remove_file(&draft);
        }
        saved
    }

    /// One writer at a time, of any process, until the file is dropped.
    fn lock(&self) -> Result<File, String> {
        let start = Instant::now();
        loop {
            let path = self.folder()?.join(".lock");
            let file = OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(&path).map_err(|e| failed(&e))?;
            // SAFETY: `file` owns a valid descriptor; closing it releases the lock.
            while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                let e = io::Error::last_os_error();
                if e.kind() != ErrorKind::WouldBlock || start.elapsed() > LOCK_WAIT {
                    return Err(failed(&e));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            // The user may have deleted the folder meanwhile: then others wait for another file.
            let own = file.metadata().map_err(|e| failed(&e))?.ino();
            if fs::symlink_metadata(&path).is_ok_and(|now| now.ino() == own) {
                return Ok(file);
            }
            if start.elapsed() > LOCK_WAIT {
                return Err("no se pudo usar la lista de dispositivos: su carpeta cambia todo el tiempo".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn failed(e: &io::Error) -> String {
    format!("no se pudo usar la lista de dispositivos: {e}")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn random(bytes: usize) -> Result<String, String> {
    let mut buffer = vec![0; bytes];
    File::open("/dev/urandom").and_then(|mut source| source.read_exact(&mut buffer)).map_err(|e| e.to_string())?;
    Ok(hex(&buffer))
}

/// The browser says it: one short line, without characters that are not seen or turn the text.
fn clean_name(name: &str) -> String {
    let shown: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|&c| !is_hidden(c) && !matches!(c, '\u{200c}' | '\u{200d}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    let line: String = shown.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME).collect();
    if line.is_empty() { "Dispositivo".into() } else { line.trim_end().into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "https://capy.example.com";

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("capy-devices-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
        fn devices(&self) -> Devices {
            Devices::new(&self.0)
        }
        fn file(&self) -> PathBuf {
            self.0.join("web-devices").join(FILE)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_device_enters_with_its_token_only_from_where_it_was_linked() {
        let dir = Dir::new("enter");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        let again = dir.devices();
        assert_eq!(again.find(&linked.token, HOME).unwrap(), Some(linked.id.clone()));
        for (token, origin) in [(linked.token.as_str(), "http://capy.example.com"), (linked.token.as_str(), "https://capy.example.com.evil.com"), (linked.id.as_str(), HOME), ("", HOME)] {
            assert_eq!(again.find(token, origin).unwrap(), None, "{origin}");
        }
        again.revoke(&linked.id).unwrap();
        again.revoke(&linked.id).unwrap();
        assert_eq!(again.find(&linked.token, HOME).unwrap(), None);
    }

    #[test]
    fn the_file_is_private_and_has_no_token() {
        let dir = Dir::new("private");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        let text = fs::read_to_string(dir.file()).unwrap();
        assert!(!text.contains(&linked.token));
        assert_eq!(linked.token.len(), 64);
        assert_eq!(fs::metadata(dir.file()).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(dir.file().parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        let shown = serde_json::to_string(&dir.devices().list(Some(&linked.id)).unwrap()).unwrap();
        assert!(!shown.contains("hash") && shown.contains("\"isThis\":true"), "{shown}");
    }

    #[test]
    fn a_broken_file_lets_nobody_in_and_stays_as_it_is() {
        let dir = Dir::new("broken");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        for text in ["{ not json", r#"{"version":2,"devices":[]}"#] {
            fs::write(dir.file(), text).unwrap();
            let devices = dir.devices();
            assert!(devices.find(&linked.token, HOME).is_err());
            assert!(devices.list(None).is_err() && devices.link("x", HOME).is_err() && devices.revoke(&linked.id).is_err() && devices.touch(&linked.id).is_err());
            assert_eq!(fs::read_to_string(dir.file()).unwrap(), text);
        }
    }

    #[test]
    fn its_folder_is_never_a_link_and_is_closed_to_others() {
        let (dir, outside) = (Dir::new("link"), Dir::new("outside"));
        fs::create_dir_all(&dir.0).unwrap();
        fs::create_dir_all(&outside.0).unwrap();
        std::os::unix::fs::symlink(&outside.0, dir.0.join("web-devices")).unwrap();
        assert!(dir.devices().link("x", HOME).is_err());
        assert!(dir.devices().ids().is_err());
        assert_eq!(fs::read_dir(&outside.0).unwrap().count(), 0);
        fs::remove_file(dir.0.join("web-devices")).unwrap();
        fs::create_dir(dir.0.join("web-devices")).unwrap();
        fs::set_permissions(dir.0.join("web-devices"), fs::Permissions::from_mode(0o755)).unwrap();
        dir.devices().link("x", HOME).unwrap();
        assert_eq!(fs::metadata(dir.0.join("web-devices")).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn refuses_one_too_many_and_drops_none() {
        let dir = Dir::new("many");
        let first = dir.devices().link("first", HOME).unwrap();
        for _ in 1..MAX_DEVICES {
            dir.devices().link("more", HOME).unwrap();
        }
        assert!(dir.devices().link("last", HOME).is_err_and(|e| e.contains("20")));
        assert!(dir.devices().find(&first.token, HOME).unwrap().is_some());
    }

    #[test]
    fn changes_made_at_once_are_all_kept() {
        let dir = Dir::new("once");
        let old: Vec<String> = (0..8).map(|_| dir.devices().link("old", HOME).unwrap().id).collect();
        std::thread::scope(|scope| {
            for id in &old {
                scope.spawn(|| dir.devices().revoke(id).unwrap());
                scope.spawn(|| dir.devices().link("new", HOME).unwrap());
            }
        });
        let names: Vec<String> = dir.devices().list(None).unwrap().into_iter().map(|device| device.name).collect();
        assert_eq!(names, vec!["new"; 8]);
    }

    #[test]
    fn using_one_that_was_revoked_does_not_bring_it_back() {
        let dir = Dir::new("touch");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        dir.devices().revoke(&linked.id).unwrap();
        dir.devices().touch(&linked.id).unwrap();
        assert!(dir.devices().ids().unwrap().is_empty());
    }

    #[test]
    fn a_name_is_one_short_line_that_is_seen() {
        assert_eq!(clean_name("Chrome\n\t en  \u{202e}Android\u{200b}"), "Chrome en Android");
        assert_eq!(clean_name(" \u{200b}\u{7}\u{2800}"), "Dispositivo");
        assert_eq!(clean_name(&"ñ".repeat(500)).chars().count(), MAX_NAME);
    }
}
