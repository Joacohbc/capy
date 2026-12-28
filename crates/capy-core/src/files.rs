//! Text file reading and writing with an expected version, so saves never clobber external edits.

use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

pub const NO_HIGHLIGHT_BYTES: u64 = 2 * 1024 * 1024;
pub const READ_ONLY_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_OPEN_BYTES: u64 = 100 * 1024 * 1024;
const BINARY_SNIFF: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub mtime_ms: u64,
    /// FNV-1a 64 of the content, as a string because JS numbers cannot hold it exactly.
    pub hash: Hash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hash(pub u64);

impl Serialize for Hash {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{:016x}", self.0))
    }
}

impl<'de> Deserialize<'de> for Hash {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        u64::from_str_radix(&text, 16).map(Hash).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TextFile {
    pub text: String,
    pub version: Version,
    pub size: u64,
    pub read_only: bool,
    pub highlight: bool,
    /// Bytes were not valid UTF-8 and were decoded lossily; saving would corrupt them.
    pub lossy: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadError {
    NotFound,
    TooLarge { size: u64 },
    Binary,
    Io { message: String },
}

/// A failure outside the read itself (the host is unreachable, the call could not run).
impl From<String> for ReadError {
    fn from(message: String) -> Self {
        Self::Io { message }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WriteOutcome {
    Saved { version: Version },
    /// The file changed on disk since `expected`; nothing was written.
    Conflict { current: Option<Version> },
}

pub fn fnv1a(bytes: &[u8]) -> Hash {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    Hash(hash)
}

fn mtime_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}

pub fn current_version(path: &Path) -> Option<Version> {
    let bytes = std::fs::read(path).ok()?;
    let meta = std::fs::metadata(path).ok()?;
    Some(Version { mtime_ms: mtime_ms(&meta), hash: fnv1a(&bytes) })
}

/// Whether this process may write `path`, whoever owns it (the mode bits alone do not say).
fn can_write(path: &Path) -> bool {
    std::ffi::CString::new(path.as_os_str().as_bytes()).is_ok_and(|p| unsafe { libc::access(p.as_ptr(), libc::W_OK) } == 0)
}

/// The file a save replaces: a symlink's target, so the link itself survives. A broken link is an error.
fn save_target(path: &Path) -> std::io::Result<PathBuf> {
    match std::fs::canonicalize(path) {
        Ok(real) => Ok(real),
        Err(e) if path.is_symlink() => Err(e),
        Err(_) => Ok(path.to_path_buf()),
    }
}

/// Saves write a temporary file next to the target, so its folder must be writable too.
fn can_save(path: &Path) -> bool {
    can_write(path) && save_target(path).is_ok_and(|target| target.parent().is_some_and(can_write))
}

pub fn read_text(path: &Path) -> Result<TextFile, ReadError> {
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => ReadError::NotFound,
        _ => ReadError::Io { message: e.to_string() },
    })?;
    let size = meta.len();
    if size > MAX_OPEN_BYTES {
        return Err(ReadError::TooLarge { size });
    }
    let mut bytes = Vec::with_capacity(size as usize);
    std::fs::File::open(path)
        .and_then(|mut f| f.read_to_end(&mut bytes))
        .map_err(|e| ReadError::Io { message: e.to_string() })?;
    if bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0) {
        return Err(ReadError::Binary);
    }
    let version = Version { mtime_ms: mtime_ms(&meta), hash: fnv1a(&bytes) };
    let (text, lossy) = match String::from_utf8(bytes) {
        Ok(text) => (text, false),
        Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), true),
    };
    let writable = meta.permissions().mode() & 0o222 != 0 && can_save(path);
    Ok(TextFile { text, version, size, read_only: size > READ_ONLY_BYTES || lossy || !writable, highlight: size <= NO_HIGHLIGHT_BYTES, lossy })
}

/// Writes atomically if the file still matches `expected` (`None` = must not exist yet, unless `force`).
pub fn write_text(path: &Path, text: &str, expected: Option<Version>, force: bool) -> std::io::Result<WriteOutcome> {
    let current = current_version(path);
    if !force {
        let unchanged = match (expected, current) {
            (Some(e), Some(c)) => e.hash == c.hash,
            (None, None) => true,
            _ => false,
        };
        if !unchanged {
            return Ok(WriteOutcome::Conflict { current });
        }
    }
    let path = &save_target(path)?;
    let permissions = std::fs::metadata(path).ok().map(|m| m.permissions());
    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".{}.capy-tmp", path.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
    std::fs::write(&tmp, text).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => std::io::Error::new(e.kind(), format!("sin permiso para escribir en {}", dir.display())),
        _ => e,
    })?;
    if let Some(p) = permissions {
        std::fs::set_permissions(&tmp, p)?;
    }
    std::fs::rename(&tmp, path)?;
    let meta = std::fs::metadata(path)?;
    Ok(WriteOutcome::Saved { version: Version { mtime_ms: mtime_ms(&meta), hash: fnv1a(text.as_bytes()) } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("capy-files-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_requires_the_expected_version() {
        let dir = temp("save");
        let path = dir.join("a.txt");
        std::fs::write(&path, "one").unwrap();
        let file = read_text(&path).unwrap();
        assert!(!file.read_only && file.highlight);
        let WriteOutcome::Saved { version } = write_text(&path, "two", Some(file.version), false).unwrap() else { panic!() };
        std::fs::write(&path, "external").unwrap();
        assert!(matches!(write_text(&path, "three", Some(version), false).unwrap(), WriteOutcome::Conflict { current: Some(_) }));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "external");
        assert!(matches!(write_text(&path, "three", Some(version), true).unwrap(), WriteOutcome::Saved { .. }));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "three");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn new_files_conflict_if_created_meanwhile_and_keep_permissions() {
        let dir = temp("new");
        let path = dir.join("b.sh");
        assert!(matches!(write_text(&path, "x", None, false).unwrap(), WriteOutcome::Saved { .. }));
        assert!(matches!(write_text(&path, "y", None, false).unwrap(), WriteOutcome::Conflict { .. }));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let v = read_text(&path).unwrap().version;
        write_text(&path, "z", Some(v), false).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o755);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saving_through_a_symlink_updates_its_target() {
        let dir = temp("link");
        let (target, link) = (dir.join("target.txt"), dir.join("link.txt"));
        std::fs::write(&target, "one").unwrap();
        std::os::unix::fs::symlink("target.txt", &link).unwrap();
        let v = read_text(&link).unwrap().version;
        assert!(matches!(write_text(&link, "two", Some(v), false).unwrap(), WriteOutcome::Saved { .. }));
        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "two");

        std::fs::remove_file(&target).unwrap();
        assert!(write_text(&link, "three", None, false).is_err());
        assert!(link.is_symlink());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_the_user_cannot_replace_is_read_only_and_says_why() {
        if unsafe { libc::geteuid() } == 0 {
            return; // root ignores permission bits
        }
        let dir = temp("perm");
        let path = dir.join("a.txt");
        std::fs::write(&path, "one").unwrap();
        let v = read_text(&path).unwrap().version;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let read_only = read_text(&path).unwrap().read_only;
        let err = write_text(&path, "two", Some(v), false).unwrap_err();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(read_only);
        assert!(err.to_string().starts_with("sin permiso para escribir en "), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one");
        // Owned by root and writable only by it, like /etc/hosts.
        assert!(read_text(Path::new("/etc/passwd")).unwrap().read_only);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_binary_and_flags_invalid_utf8() {
        let dir = temp("bin");
        std::fs::write(dir.join("bin"), [0u8, 1, 2]).unwrap();
        assert_eq!(read_text(&dir.join("bin")).unwrap_err(), ReadError::Binary);
        std::fs::write(dir.join("latin1"), [b'a', 0xe9, b'b']).unwrap();
        let f = read_text(&dir.join("latin1")).unwrap();
        assert!(f.lossy && f.read_only);
        assert_eq!(read_text(&dir.join("missing")).unwrap_err(), ReadError::NotFound);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hash_serializes_as_hex_string() {
        let v = Version { mtime_ms: 1, hash: Hash(255) };
        let json = serde_json::to_string(&v).unwrap();
        assert_eq!(json, r#"{"mtime_ms":1,"hash":"00000000000000ff"}"#);
        assert_eq!(serde_json::from_str::<Version>(&json).unwrap(), v);
    }
}
