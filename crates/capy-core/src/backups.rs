//! Hot-exit backups of unsaved buffers, bounded by count and total size (oldest dropped first).

use std::path::{Path, PathBuf};

pub const MAX_FILES: usize = 50;
pub const MAX_TOTAL_BYTES: u64 = 20 * 1024 * 1024;

pub struct Backups {
    dir: PathBuf,
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 128 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Backups {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, key: &str) -> Result<PathBuf, String> {
        if valid_key(key) {
            Ok(self.dir.join(format!("{key}.json")))
        } else {
            Err(format!("invalid backup key: {key}"))
        }
    }

    pub fn write(&self, key: &str, json: &str) -> Result<(), String> {
        if json.len() as u64 > MAX_TOTAL_BYTES {
            return Err("buffer demasiado grande para el backup".into());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        crate::state::write_atomic(&self.path(key)?, json.as_bytes()).map_err(|e| e.to_string())?;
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

    pub fn delete(&self, key: &str) -> Result<(), String> {
        match std::fs::remove_file(self.path(key)?) {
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
        b.write("p-1", "{}").unwrap();
        assert_eq!(b.read("p-1").unwrap().as_deref(), Some("{}"));
        assert!(b.write("../x", "{}").is_err());
        for i in 0..MAX_FILES + 5 {
            b.write(&format!("k{i}"), "{}").unwrap();
        }
        assert!(b.keys().len() <= MAX_FILES);
        b.delete("k0").unwrap();
        b.delete("missing").unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
