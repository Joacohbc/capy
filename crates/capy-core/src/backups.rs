//! Hot-exit backups of unsaved buffers, bounded by count and total size (oldest dropped first).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::Deserialize;

pub const MAX_FILES: usize = 50;
pub const MAX_TOTAL_BYTES: u64 = 20 * 1024 * 1024;
const MAX_TURNS: usize = 1000;

/// The place of a change among those of its page. In a browser, one that was sent through a
/// connection that was cut can arrive after a newer one that came through the next.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Turn {
    pub page: String,
    pub number: u64,
}

pub struct Backups {
    dir: PathBuf,
    /// The last change of each key.
    turns: Mutex<HashMap<String, Turn>>,
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 128 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Backups {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, turns: Mutex::default() }
    }

    fn path(&self, key: &str) -> Result<PathBuf, String> {
        if valid_key(key) {
            Ok(self.dir.join(format!("{key}.json")))
        } else {
            Err(format!("invalid backup key: {key}"))
        }
    }

    /// None: a newer change of the same page is already done. Held until this one is done too.
    fn take_turn(&self, key: &str, turn: Option<Turn>) -> Option<MutexGuard<'_, HashMap<String, Turn>>> {
        let mut turns = self.turns.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(turn) = turn {
            if turns.get(key).is_some_and(|last| last.page == turn.page && last.number > turn.number) {
                return None;
            }
            if turns.len() >= MAX_TURNS {
                turns.clear();
            }
            turns.insert(key.into(), turn);
        }
        Some(turns)
    }

    pub fn write(&self, key: &str, json: &str, turn: Option<Turn>) -> Result<(), String> {
        if json.len() as u64 > MAX_TOTAL_BYTES {
            return Err("buffer demasiado grande para el backup".into());
        }
        let path = self.path(key)?;
        let Some(_turn) = self.take_turn(key, turn) else { return Ok(()) };
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        crate::state::write_atomic(&path, json.as_bytes()).map_err(|e| e.to_string())?;
        self.enforce_limits();
        Ok(())
    }

    pub fn read(&self, key: &str) -> Result<Option<String>, String> {
        match std::fs::read_to_string(self.path(key)?) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn delete(&self, key: &str, turn: Option<Turn>) -> Result<(), String> {
        let path = self.path(key)?;
        let Some(_turn) = self.take_turn(key, turn) else { return Ok(()) };
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    /// Keys of every stored backup (used to drop orphans after restoring the layout).
    pub fn keys(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return vec![] };
        entries.flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_owned)).collect()
    }

    fn enforce_limits(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return };
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), e.path()))
            })
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        let mut total = 0;
        for (i, (_, len, path)) in files.iter().enumerate() {
            total += len;
            if i >= MAX_FILES || total > MAX_TOTAL_BYTES {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_limits_and_key_validation() {
        let dir = std::env::temp_dir().join(format!("capy-backups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let b = Backups::new(dir.clone());
        b.write("p-1", "{}", None).unwrap();
        assert_eq!(b.read("p-1").unwrap().as_deref(), Some("{}"));
        assert!(b.write("../x", "{}", None).is_err());
        for i in 0..MAX_FILES + 5 {
            b.write(&format!("k{i}"), "{}", None).unwrap();
        }
        assert!(b.keys().len() <= MAX_FILES);
        b.delete("k0", None).unwrap();
        b.delete("missing", None).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_change_that_arrives_late_does_not_go_over_a_newer_one() {
        let dir = std::env::temp_dir().join(format!("capy-backups-turns-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let b = Backups::new(dir.clone());
        let turn = |page: &str, number| Some(Turn { page: page.into(), number });
        b.write("p", "2", turn("a", 2)).unwrap();
        b.write("p", "1", turn("a", 1)).unwrap();
        assert_eq!(b.read("p").unwrap().as_deref(), Some("2"));
        b.delete("p", turn("a", 3)).unwrap();
        b.write("p", "2", turn("a", 2)).unwrap();
        assert_eq!(b.read("p").unwrap(), None, "a file that was saved does not get its backup again");
        b.write("p", "again", turn("b", 1)).unwrap();
        assert_eq!(b.read("p").unwrap().as_deref(), Some("again"), "a page that loaded again counts from one");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
