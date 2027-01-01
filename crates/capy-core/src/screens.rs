//! The screens that show capy: each `capy-web` writes the screens of its browsers for the others.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use crate::control::asker::Process;

const MAX_CLIENTS: usize = 32;
const MAX_FILE: u64 = 64 * 1024;
const MAX_DEVICE_CHARS: usize = 80;
const MAX_PAGE: usize = 64;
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
    /// Which page it is, so that one that connects again is not two while its old connection ends.
    #[serde(default, skip_serializing)]
    pub page: String,
}

/// The screens reported by the browsers of one `capy-web`, kept in `<dir>/<pid>-<when it started>.json`.
pub struct Screens {
    dir: PathBuf,
    path: PathBuf,
    clients: Mutex<HashMap<String, Screen>>,
}

impl Screens {
    pub fn new(dir: PathBuf) -> Self {
        let started = Process::of(std::process::id()).map_or(0, |own| own.started);
        let path = dir.join(format!("{}-{started}.json", std::process::id()));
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
        // The old connection of this page, which had something left to say.
        if !screen.page.is_empty() && clients.iter().any(|(other, old)| old.page == screen.page && is_newer(other, client)) {
            return Ok(());
        }
        let mut next = clients.clone();
        next.retain(|other, old| other == client || screen.page.is_empty() || old.page != screen.page);
        if !next.contains_key(client) && next.len() >= MAX_CLIENTS {
            return Err(format!("este capy-web ya tiene {MAX_CLIENTS} pantallas conectadas"));
        }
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
        if !is_own(&self.dir) {
            return Err(format!("{} no es una carpeta de este usuario", self.dir.display()));
        }
        let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700));
        let mut list: Vec<&Screen> = clients.values().collect();
        list.sort_by(|a, b| a.device.cmp(&b.device));
        let bytes = serde_json::to_vec(&list).map_err(|e| e.to_string())?;
        static WRITES: AtomicU64 = AtomicU64::new(0);
        let tmp = self.dir.join(format!("{}.{}.tmp", self.path.file_stem().unwrap_or_default().to_string_lossy(), WRITES.fetch_add(1, Ordering::Relaxed)));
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

/// Clients are numbered as they connect.
fn is_newer(client: &str, than: &str) -> bool {
    (client.len(), client) > (than.len(), than)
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
    if screen.page.len() > MAX_PAGE {
        return Err("el identificador de la página es demasiado largo".into());
    }
    screen.device = clean_device(&screen.device);
    Ok(screen)
}

fn clean_device(device: &str) -> String {
    let shown: String = device.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    shown.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_DEVICE_CHARS).collect()
}

/// Without `XDG_RUNTIME_DIR` it is in `/tmp`, where another user can make it first.
fn is_own(dir: &Path) -> bool {
    let is_own = |dir: &Path| fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir() && meta.uid() == current_uid());
    is_own(dir) && dir.parent().is_some_and(is_own)
}

fn read(path: &Path) -> Option<Vec<Screen>> {
    let file = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path).ok()?;
    let mut text = String::new();
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    let screens: Vec<Screen> = serde_json::from_str(&text).ok()?;
    Some(screens.into_iter().filter_map(|screen| clean(screen).ok()).take(MAX_CLIENTS).collect())
}

/// Whether the process that wrote it, and not another one with its number, still runs.
fn is_of_a_living(name: &str) -> bool {
    let writer = name.split('.').next().and_then(|name| name.split_once('-'));
    writer.and_then(|(pid, started)| Some(Process { pid: pid.parse().ok()?, started: started.parse().ok()? })).is_some_and(|writer| Process::of(writer.pid) == Some(writer))
}

/// Every screen of the living `capy-web` processes, sorted by device. Dead processes' files are removed.
pub fn all(dir: &Path) -> Vec<Screen> {
    let mut screens = Vec::new();
    if !is_own(dir) {
        return screens;
    }
    let Ok(entries) = fs::read_dir(dir) else { return screens };
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_of_a_living(&entry.file_name().to_string_lossy()) {
            let _ = fs::remove_file(&path);
        } else if path.extension().is_some_and(|end| end == "json") {
            screens.extend(read(&path).unwrap_or_default());
        }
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
    fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0)
}
