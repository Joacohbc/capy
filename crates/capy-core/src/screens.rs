//! The screens that show capy: each `capy-web` writes the screens of its browsers for the others.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

const MAX_CLIENTS: usize = 32;
const MAX_DEVICE_CHARS: usize = 80;
const MIN_SIDE: u32 = 1;
const MAX_SIDE: u32 = 20_000;
const MIN_SCALE: f64 = 0.1;
const MAX_SCALE: f64 = 10.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    #[serde(default)]
    pub device: String,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub touch: bool,
    pub visible: bool,
}

/// The screens reported by the browsers of one `capy-web`, kept in `<dir>/<pid>.json`.
pub struct Screens {
    dir: PathBuf,
    path: PathBuf,
    clients: Mutex<HashMap<String, Screen>>,
}

impl Screens {
    pub fn new(dir: PathBuf) -> Self {
        let path = dir.join(format!("{}.json", std::process::id()));
        Self { dir, path, clients: Mutex::new(HashMap::new()) }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn set(&self, client: &str, screen: Screen) -> Result<(), String> {
        let screen = clean(screen)?;
        let mut clients = lock(&self.clients);
        if clients.get(client) == Some(&screen) {
            return Ok(());
        }
        if !clients.contains_key(client) && clients.len() >= MAX_CLIENTS {
            return Err(format!("este capy-web ya tiene {MAX_CLIENTS} pantallas conectadas"));
        }
        let mut next = clients.clone();
        next.insert(client.to_owned(), screen);
        self.write(&next)?;
        *clients = next;
        Ok(())
    }

    pub fn forget(&self, client: &str) {
        let mut clients = lock(&self.clients);
        if clients.remove(client).is_none() {
            return;
        }
        if clients.is_empty() {
            let _ = fs::remove_file(&self.path);
        } else {
            let _ = self.write(&clients);
        }
    }

    pub fn close(&self) {
        lock(&self.clients).clear();
        let _ = fs::remove_file(&self.path);
    }

    fn write(&self, clients: &HashMap<String, Screen>) -> Result<(), String> {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.dir).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700));
        let mut list: Vec<&Screen> = clients.values().collect();
        list.sort_by(|a, b| a.device.cmp(&b.device));
        let bytes = serde_json::to_vec(&list).map_err(|e| e.to_string())?;
        static WRITES: AtomicU64 = AtomicU64::new(0);
        let tmp = self.dir.join(format!(".{}.tmp-{}", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)));
        let written = (|| {
            let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&tmp, &self.path)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        written.map_err(|e| e.to_string())
    }
}

impl Drop for Screens {
    fn drop(&mut self) {
        self.close();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn clean(mut screen: Screen) -> Result<Screen, String> {
    if !(MIN_SIDE..=MAX_SIDE).contains(&screen.width) || !(MIN_SIDE..=MAX_SIDE).contains(&screen.height) {
        return Err(format!("el tamaño de la pantalla debe estar entre {MIN_SIDE} y {MAX_SIDE}"));
    }
    if !(MIN_SCALE..=MAX_SCALE).contains(&screen.scale) {
        return Err(format!("la escala de la pantalla debe estar entre {MIN_SCALE} y {MAX_SCALE}"));
    }
    screen.device = clean_device(&screen.device);
    Ok(screen)
}

fn clean_device(device: &str) -> String {
    let shown: String = device.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    shown.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_DEVICE_CHARS).collect()
}

/// Every screen of the living `capy-web` processes, sorted by device. Dead processes' files are removed.
pub fn all(dir: &Path) -> Vec<Screen> {
    let mut screens = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else { return screens };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(pid) = path.file_stem().and_then(|stem| stem.to_str()).and_then(|stem| stem.parse::<u32>().ok()) else { continue };
        if !Path::new("/proc").join(pid.to_string()).exists() {
            let _ = fs::remove_file(&path);
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let Ok(mut list) = serde_json::from_str::<Vec<Screen>>(&text) else { continue };
        screens.append(&mut list);
    }
    screens.sort_by(|a, b| a.device.cmp(&b.device));
    screens
}

/// `$XDG_RUNTIME_DIR/capy/screens`, or `/tmp/capy-<uid>/screens` as the capyd socket.
pub fn default_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(|d| PathBuf::from(d).join("capy"))
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/capy-{}", current_uid())));
    base.join("screens")
}

fn current_uid() -> u32 {
    fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(0)
}
