//! Durable UI state under `$XDG_STATE_HOME/capy` (default `~/.local/state/capy`).

use std::fs;
use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::path::{Path, PathBuf};

pub fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("capy")
}

/// Writes via a temp file + rename so a crash never leaves a truncated file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    fs::create_dir_all(dir)?;
    // Another for each write: two connections of a browser can write the same file at once.
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let tmp = dir.join(format!(".{}.tmp-{}-{}", path.file_name().and_then(|n| n.to_str()).unwrap_or("state"), std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)
}

/// Named JSON documents (`session`, `history`, ...) stored as `<dir>/<name>.json`.
pub struct StateStore {
    dir: PathBuf,
}

impl StateStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn load(&self, name: &str) -> io::Result<Option<String>> {
        let path = self.path(name)?;
        match fs::read_to_string(&path) {
            Ok(text) if serde_json::from_str::<serde_json::Value>(&text).is_ok() => Ok(Some(text)),
            Ok(_) => {
                let _ = fs::rename(&path, path.with_extension("json.bak"));
                Ok(None)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, name: &str, json: &str) -> io::Result<()> {
        serde_json::from_str::<serde_json::Value>(json).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        write_atomic(&self.path(name)?, json.as_bytes())
    }

    fn path(&self, name: &str) -> io::Result<PathBuf> {
        let valid = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !valid {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("invalid state name: {name}")));
        }
        Ok(self.dir.join(format!("{name}.json")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (StateStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("capy-state-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&dir);
        (StateStore::new(dir.clone()), dir)
    }

    #[test]
    fn save_then_load_round_trips() {
        let (s, dir) = store();
        s.save("session", r#"{"a":1}"#).unwrap();
        assert_eq!(s.load("session").unwrap().as_deref(), Some(r#"{"a":1}"#));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_document_is_none() {
        let (s, _) = store();
        assert_eq!(s.load("nothing").unwrap(), None);
    }

    #[test]
    fn corrupt_document_is_moved_aside() {
        let (s, dir) = store();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.json"), "{broken").unwrap();
        assert_eq!(s.load("session").unwrap(), None);
        assert!(dir.join("session.json.bak").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn path_traversal_names_are_rejected() {
        let (s, _) = store();
        assert!(s.save("../evil", "{}").is_err());
        assert!(s.save("", "{}").is_err());
    }

    #[test]
    fn invalid_json_is_not_written() {
        let (s, _) = store();
        assert!(s.save("session", "not json").is_err());
    }
}
