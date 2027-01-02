//! User configuration under `$XDG_CONFIG_HOME/capy` (default `~/.config/capy`), hot-reloaded.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// Documents the UI may read; anything else is rejected to keep the surface small.
pub const DOCUMENTS: &[&str] = &["settings", "keys", "aliases", "agents", "projects"];
const DEBOUNCE: Duration = Duration::from_millis(150);

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("capy")
}

pub struct ConfigStore {
    dir: PathBuf,
}

impl ConfigStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn read(&self, name: &str) -> Result<Option<String>, String> {
        if !DOCUMENTS.contains(&name) {
            return Err(format!("unknown config document: {name}"));
        }
        match std::fs::read_to_string(self.dir.join(format!("{name}.json"))) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Sets one top-level key, refusing files with comments so user formatting is never lost.
    pub fn set_key(&self, name: &str, key: &str, value: serde_json::Value) -> Result<(), String> {
        let existing = self.read(name)?.unwrap_or_else(|| "{}".into());
        if crate::theme::strip_jsonc(&existing) != existing {
            return Err(format!("{name}.json tiene comentarios; edítalo a mano"));
        }
        let mut doc: serde_json::Value = serde_json::from_str(&existing).map_err(|e| e.to_string())?;
        let obj = doc.as_object_mut().ok_or_else(|| format!("{name}.json no es un objeto"))?;
        // null means "back to the default": drop the key so the file only holds real overrides.
        if value.is_null() {
            obj.remove(key);
        } else {
            obj.insert(key.to_owned(), value);
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n";
        crate::state::write_atomic(&self.dir.join(format!("{name}.json")), text.as_bytes()).map_err(|e| e.to_string())
    }

    /// Calls `on_change(document)` (debounced) whenever a known document changes on disk.
    pub fn watch(&self, on_change: impl Fn(&str) + Send + 'static) -> notify::Result<RecommendedWatcher> {
        std::fs::create_dir_all(&self.dir)?;
        let (tx, rx) = mpsc::channel::<String>();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(event) = res else { return };
            // Reads raise Access events (open/close-nowrite); reacting to them made every reload
            // of a document trigger the next one, in a loop at the debounce rate.
            if matches!(event.kind, notify::EventKind::Access(_)) {
                return;
            }
            for path in event.paths {
                let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
                let is_json = path.extension().is_some_and(|e| e == "json");
                if is_json && DOCUMENTS.contains(&name) {
                    let _ = tx.send(name.to_string());
                }
            }
        })?;
        watcher.watch(&self.dir, RecursiveMode::NonRecursive)?;
        std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut changed = vec![first];
                while let Ok(more) = rx.recv_timeout(DEBOUNCE) {
                    changed.push(more);
                }
                changed.sort();
                changed.dedup();
                for name in changed {
                    on_change(&name);
                }
            }
        });
        Ok(watcher)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("capy-config-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn reads_known_documents_only() {
        let dir = temp_dir("read");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("keys.json"), "{}").unwrap();
        let store = ConfigStore::new(dir.clone());
        assert_eq!(store.read("keys").unwrap().as_deref(), Some("{}"));
        assert_eq!(store.read("settings").unwrap(), None);
        assert!(store.read("../etc/passwd").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn set_key_with_null_removes_the_key() {
        let dir = std::env::temp_dir().join(format!("capy-config-null-{}", std::process::id()));
        let store = ConfigStore::new(dir.clone());
        store.set_key("settings", "a", serde_json::json!(1)).unwrap();
        store.set_key("settings", "b", serde_json::json!(2)).unwrap();
        store.set_key("settings", "a", serde_json::Value::Null).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&store.read("settings").unwrap().unwrap()).unwrap();
        assert_eq!(doc, serde_json::json!({ "b": 2 }));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn set_key_preserves_other_keys_and_refuses_comments() {
        let dir = temp_dir("set");
        let store = ConfigStore::new(dir.clone());
        store.set_key("settings", "theme", serde_json::json!("Dark")).unwrap();
        store.set_key("settings", "x", serde_json::json!(1)).unwrap();
        let v: serde_json::Value = serde_json::from_str(&store.read("settings").unwrap().unwrap()).unwrap();
        assert_eq!(v, serde_json::json!({"theme": "Dark", "x": 1}));
        std::fs::write(dir.join("settings.json"), "{ // mine\n \"a\": 1 }").unwrap();
        assert!(store.set_key("settings", "theme", serde_json::json!("Light")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn watch_reports_changes_debounced() {
        let dir = temp_dir("watch");
        let store = ConfigStore::new(dir.clone());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let _watcher = store.watch(move |name| sink.lock().unwrap().push(name.to_string())).unwrap();
        std::fs::write(dir.join("keys.json"), "{}").unwrap();
        std::fs::write(dir.join("keys.json"), "{\"a\":1}").unwrap();
        std::fs::write(dir.join("ignored.txt"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(*seen.lock().unwrap(), vec!["keys".to_string()]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reading_a_document_is_not_a_change() {
        let dir = temp_dir("watch-read");
        let store = ConfigStore::new(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "{}").unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let _watcher = store.watch(move |name| sink.lock().unwrap().push(name.to_string())).unwrap();
        for _ in 0..3 {
            let _ = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        }
        std::thread::sleep(Duration::from_millis(500));
        assert!(seen.lock().unwrap().is_empty(), "reads reported as changes: {:?}", seen.lock().unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
