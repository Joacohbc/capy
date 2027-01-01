//! The headless browsers behind the panels: one process per browser and profile, started with the
//! first panel that needs it and closed with the last.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde_json::json;

use super::cdp::{lock, Client};
use super::tab::{Tab, Viewer};
use super::{installed, is_agent, is_panel_url, is_profile_name, is_temporary};

/// A panel hidden for this long is unloaded; it loads its address again when shown.
pub const HIDDEN_LIMIT: Duration = Duration::from_secs(5 * 60);
const MAX_PANELS: usize = 16;
const EXIT_WAIT: Duration = Duration::from_secs(5);
/// How long to wait for a profile: the browser of a capy that just restarted is still closing.
const PROFILE_WAIT: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 3000 });

/// Browser id and profile.
type Key = (String, String);
/// Pages by protocol session.
type Tabs = Arc<Mutex<HashMap<String, Arc<Tab>>>>;

/// A profile folder of capy, locked: two processes on the same one would corrupt it. The browser
/// inherits the lock, so it lasts until both capy and the browser are done.
struct ProfileDir {
    path: PathBuf,
    temporary: bool,
    lock: File,
}

impl Drop for ProfileDir {
    fn drop(&mut self) {
        // A helper process of the browser may still be writing.
        for _ in 0..if self.temporary { 10 } else { 0 } {
            if std::fs::remove_dir_all(&self.path).is_ok() || !self.path.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// A copy of a descriptor above 3 and 4, where the browser gets its pipes: putting one in place
/// must not overwrite another.
fn above_pipes(fd: &impl AsRawFd) -> std::io::Result<OwnedFd> {
    // SAFETY: duplicates a descriptor we own; the result is ours.
    let copy = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 10) };
    if copy < 0 { Err(std::io::Error::last_os_error()) } else { Ok(unsafe { OwnedFd::from_raw_fd(copy) }) }
}

fn private_dir(path: &Path) -> Result<(), String> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path)
        .and_then(|()| std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)))
        .map_err(|e| format!("no se pudo crear {}: {e}", path.display()))
}

/// A folder no earlier session used, so nothing one left behind reaches the next.
fn clean_dir(root: &Path, browser: &str) -> Result<PathBuf, String> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    private_dir(root)?;
    loop {
        let path = root.join(format!(".clean-{}-{}-{browser}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match std::fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("no se pudo crear {}: {e}", path.display())),
        }
    }
}

fn open_profile(root: &Path, (browser, profile): &Key) -> Result<ProfileDir, String> {
    let temporary = is_temporary(profile);
    if !temporary && !is_profile_name(profile) {
        return Err("nombre de perfil inválido: usa letras, números, - y _".into());
    }
    let path = if temporary { clean_dir(root, browser)? } else { root.join(browser).join(profile) };
    private_dir(&path)?;
    let file = File::create(path.join("capy.lock")).and_then(|f| above_pipes(&f).map(File::from)).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + PROFILE_WAIT;
    // SAFETY: flock on a descriptor we own.
    while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        if Instant::now() >= deadline {
            return Err(format!("el perfil «{profile}» está en uso por otra ventana de capy"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(ProfileDir { path, temporary, lock: file })
}

/// Clean sessions of a capy that died before deleting them.
fn sweep_clean(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|n| n.strip_prefix(".clean-")).and_then(|n| n.split('-').next()) else { continue };
        if pid.parse::<u32>().is_ok() && !Path::new("/proc").join(pid).exists() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn base_args(dir: &Path) -> Vec<String> {
    vec![format!("--user-data-dir={}", dir.display()), "--no-first-run".into(), "--no-default-browser-check".into()]
}

fn headless_args(dir: &Path) -> Vec<String> {
    let mut args = base_args(dir);
    args.extend(["--headless=new", "--remote-debugging-pipe", "--mute-audio", "--deny-permission-prompts", "about:blank"].map(String::from));
    args
}

/// Leaves the profile's lock open in the process about to start.
fn inherit(cmd: &mut Command, lock: &File) {
    let fd = lock.as_raw_fd();
    // SAFETY: only an async-signal-safe call, on a descriptor open until after the spawn.
    unsafe {
        cmd.pre_exec(move || if libc::fcntl(fd, libc::F_SETFD, 0) < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) });
    }
}

/// The browser reads commands on descriptor 3 and answers on 4.
fn spawn_with_pipes(bin: &Path, args: &[String], lock: &File) -> std::io::Result<(Child, std::io::PipeReader, std::io::PipeWriter)> {
    let (commands, writer) = std::io::pipe()?;
    let (reader, answers) = std::io::pipe()?;
    let (commands, answers) = (above_pipes(&commands)?, above_pipes(&answers)?);
    let (stdin, stdout) = (commands.as_raw_fd(), answers.as_raw_fd());
    let mut cmd = Command::new(bin);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    crate::env::scrub_agent_markers(&mut cmd);
    inherit(&mut cmd, lock);
    // SAFETY: only async-signal-safe calls; `dup2` clears close-on-exec on 3 and 4.
    unsafe {
        cmd.pre_exec(move || {
            if libc::dup2(stdin, 3) < 0 || libc::dup2(stdout, 4) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok((cmd.spawn()?, reader, writer))
}

fn wait_exit(child: &mut Child) {
    let deadline = Instant::now() + EXIT_WAIT;
    while Instant::now() < deadline {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let _ = child.kill();
    let _ = child.wait();
}

struct Browser {
    client: Arc<Client>,
    tabs: Tabs,
    /// Every page capy opened here; any other one is closed.
    own: Arc<Mutex<HashSet<String>>>,
    /// Until it stops; the profile is unlocked (and a clean one deleted) only after it exits.
    process: Mutex<Option<(Child, ProfileDir)>>,
}

impl Browser {
    fn start(bin: &Path, dir: ProfileDir) -> Result<Arc<Browser>, String> {
        let (child, reader, writer) = spawn_with_pipes(bin, &headless_args(&dir.path), &dir.lock).map_err(|e| format!("no se pudo abrir el navegador: {e}"))?;
        let browser = Browser::connect(reader, writer, Some((child, dir)));
        let ready = browser
            .client
            .call("", "Target.setDiscoverTargets", json!({ "discover": true }))
            .and_then(|_| browser.client.call("", "Browser.setDownloadBehavior", json!({ "behavior": "deny" })))
            // An empty list rejects them all, also the ones the user allowed while signing in.
            .and_then(|_| browser.client.call("", "Browser.grantPermissions", json!({ "permissions": [] })));
        if let Err(e) = ready {
            browser.stop("crash");
            return Err(format!("no se pudo iniciar el navegador: {e}"));
        }
        Ok(browser)
    }

    fn connect(reader: impl std::io::Read + Send + 'static, writer: impl std::io::Write + Send + 'static, process: Option<(Child, ProfileDir)>) -> Arc<Browser> {
        let tabs: Tabs = Arc::default();
        let own: Arc<Mutex<HashSet<String>>> = Arc::default();
        let (routes, closing, ours) = (tabs.clone(), tabs.clone(), own.clone());
        let client = Client::start(
            reader,
            writer,
            move |client, event| {
                if event.method == "Target.targetCrashed" {
                    // The page never answers again: forgotten, so the panel opens a new one.
                    let gone = {
                        let mut tabs = lock(&routes);
                        let session = tabs.iter().find(|(_, tab)| event.params["targetId"] == tab.target.as_str()).map(|(s, _)| s.clone());
                        session.and_then(|s| tabs.remove(&s))
                    };
                    if let Some(tab) = gone {
                        tab.close();
                        tab.emit(json!({ "kind": "closed", "reason": "crash" }));
                    }
                    return;
                }
                if !event.session.is_empty() {
                    let tab = lock(&routes).get(&event.session).cloned();
                    if let Some(tab) = tab {
                        tab.on_event(event);
                    }
                    return;
                }
                match event.method.as_str() {
                    "Target.targetCreated" | "Target.targetInfoChanged" => {
                        let info = &event.params["targetInfo"];
                        let (id, url) = (info["targetId"].as_str().unwrap_or_default(), info["url"].as_str().unwrap_or_default());
                        let opened = info["openerId"].is_string();
                        // The browser's own first page, or one of ours on its way, is still blank.
                        let blank = matches!(url, "" | "about:blank") && !opened;
                        // `insert`: a page being closed still reports changes.
                        if info["type"] != "page" || blank || !lock(&ours).insert(id.to_owned()) {
                            return;
                        }
                        let _ = client.send("", "Target.closeTarget", json!({ "targetId": id }));
                        // One with an opener was announced by `Page.windowOpen`. A Ctrl or middle
                        // click is not, so it belongs to the panel clicked last.
                        if !opened && is_panel_url(url) {
                            let tabs: Vec<_> = lock(&routes).values().cloned().collect();
                            let clicked = tabs.iter().filter_map(|tab| Some((tab.take_click()?, tab))).max_by_key(|(at, _)| *at);
                            if let Some((_, tab)) = clicked {
                                tab.popup(url);
                            }
                        }
                    }
                    "Target.detachedFromTarget" => {
                        let gone = lock(&routes).remove(event.params["sessionId"].as_str().unwrap_or_default());
                        if let Some(tab) = gone {
                            tab.emit(json!({ "kind": "closed", "reason": "crash" }));
                        }
                    }
                    _ => {}
                }
            },
            move || {
                let gone: Vec<_> = lock(&closing).drain().map(|(_, tab)| tab).collect();
                for tab in gone {
                    tab.emit(json!({ "kind": "closed", "reason": "crash" }));
                }
            },
        );
        Arc::new(Browser { client, tabs, own, process: Mutex::new(process) })
    }

    fn open(&self, url: &str, viewer: Viewer, for_agent: bool) -> Result<Arc<Tab>, String> {
        let tab = Arc::new(Tab::create(self.client.clone(), viewer, for_agent)?);
        lock(&self.own).insert(tab.target.clone());
        lock(&self.tabs).insert(tab.session.clone(), tab.clone());
        if let Err(e) = tab.begin(url) {
            self.close_tab(&tab);
            return Err(e);
        }
        Ok(tab)
    }

    /// Forgets the page before closing it, so it does not report itself as crashed.
    fn close_tab(&self, tab: &Tab) {
        lock(&self.tabs).remove(&tab.session);
        tab.close();
    }

    /// Closes the browser and waits, so its profile is saved and free afterwards.
    fn stop(&self, reason: &str) {
        let tabs: Vec<_> = lock(&self.tabs).drain().map(|(_, tab)| tab).collect();
        for tab in tabs {
            tab.emit(json!({ "kind": "closed", "reason": reason }));
        }
        let _ = self.client.send("", "Browser.close", json!({}));
        if let Some((mut child, dir)) = lock(&self.process).take() {
            wait_exit(&mut child);
            drop(dir);
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    browsers: HashMap<Key, Arc<Browser>>,
    pub(super) panels: HashMap<String, (Key, Arc<Tab>)>,
    /// Panels of a clean session unloaded while hidden: the session lasts until they are closed.
    resting: HashMap<String, Key>,
    /// The viewer each panel opened last; none once the panel is closed.
    current: HashMap<String, String>,
    /// Profiles whose sign-in window is open.
    signing_in: HashSet<Key>,
    /// Sessions of agents that the user lets use the web.
    pub(super) allowed: HashSet<String>,
    sweeping: bool,
    /// capy is closing: an [`open`](Pool::open) still waiting its turn must not start a browser.
    closed: bool,
}

/// Every browser panel of this capy window, by panel id.
pub struct Pool {
    root: PathBuf,
    pub(super) state: Mutex<State>,
    /// Starting and stopping browsers, one at a time: held while waiting, unlike `state`.
    lifecycle: Mutex<()>,
    me: Weak<Pool>,
}

impl Pool {
    /// `root` holds capy's own browser profiles: `<root>/<browser>/<profile>`.
    pub fn new(root: PathBuf) -> Arc<Pool> {
        Arc::new_cyclic(|me| Pool { root, state: Mutex::default(), lifecycle: Mutex::default(), me: me.clone() })
    }

    /// Whether `profile` is the session of an agent, never one of the user's profiles.
    pub fn is_agent_profile(profile: &str) -> bool {
        is_agent(profile)
    }

    /// capy's profiles for a browser, by name.
    pub fn profiles(&self, browser: &str) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.root.join(browser)) else { return Vec::new() };
        let mut names: Vec<String> = entries.flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).filter(|n| is_profile_name(n)).collect();
        names.sort();
        names
    }

    /// Announces an [`open`](Pool::open), in the order the user acts: opening waits its turn, and
    /// by then the panel may be closed or shown by a newer viewer.
    pub fn expect(&self, panel: &str, viewer: &str) {
        lock(&self.state).current.insert(panel.into(), viewer.into());
    }

    /// Announces a [`close`](Pool::close), like [`expect`](Pool::expect).
    pub fn forget(&self, panel: &str) {
        lock(&self.state).current.remove(panel);
    }

    /// Shows `panel`: brings back its page if it is still loaded, or opens `url`.
    pub fn open(&self, panel: &str, browser: &str, profile: &str, url: &str, viewer: Viewer) -> Result<(), String> {
        let key: Key = (browser.into(), profile.into());
        let _guard = lock(&self.lifecycle);
        if lock(&self.state).current.get(panel) != Some(&viewer.id) {
            return Ok(());
        }
        if lock(&self.state).closed {
            return Err("capy se está cerrando".into());
        }
        if lock(&self.state).signing_in.contains(&key) {
            (viewer.sink)(json!({ "kind": "closed", "reason": "signIn" }));
            return Ok(());
        }
        if is_agent(profile) && !self.is_allowed(profile) {
            (viewer.sink)(json!({ "kind": "closed", "reason": "agent" }));
            return Ok(());
        }
        let resting = lock(&self.state).resting.get(panel) == Some(&key);
        let opened = self.open_page(panel, &key, url, viewer);
        if opened.is_err() && resting {
            lock(&self.state).resting.insert(panel.into(), key);
        }
        // Also if it opened: it may have taken the last page of another browser.
        self.stop_unused();
        opened
    }

    /// The caller holds `lifecycle`, and stops the browser if this fails.
    fn open_page(&self, panel: &str, key: &Key, url: &str, viewer: Viewer) -> Result<(), String> {
        let browser = key.0.as_str();
        if let Some(tab) = self.live_tab(panel, key) {
            return tab.show(viewer);
        }
        if !is_panel_url(url) {
            return Err("solo se abren direcciones https o http locales".into());
        }
        self.drop_panel(panel);
        if lock(&self.state).panels.len() >= MAX_PANELS {
            self.drop_left();
        }
        if lock(&self.state).panels.len() >= MAX_PANELS {
            return Err(format!("hay demasiados paneles web abiertos (máximo {MAX_PANELS})"));
        }
        let running = lock(&self.state).browsers.get(key).filter(|b| !b.client.is_closed()).cloned();
        let running = match running {
            Some(b) => b,
            None => {
                // One that died: collect it so its profile is unlocked.
                let dead = lock(&self.state).browsers.remove(key);
                if let Some(dead) = dead {
                    dead.stop("crash");
                }
                let (_, bin) = installed(browser)?;
                sweep_clean(&self.root);
                let started = Browser::start(&bin, open_profile(&self.root, key)?)?;
                lock(&self.state).browsers.insert(key.clone(), started.clone());
                started
            }
        };
        let tab = running.open(url, viewer, is_agent(&key.1))?;
        lock(&self.state).panels.insert(panel.into(), (key.clone(), tab));
        Ok(())
    }

    fn live_tab(&self, panel: &str, key: &Key) -> Option<Arc<Tab>> {
        let st = lock(&self.state);
        let (of, tab) = st.panels.get(panel)?;
        let alive = of == key && st.browsers.get(key).is_some_and(|b| lock(&b.tabs).contains_key(&tab.session));
        alive.then(|| tab.clone())
    }

    pub fn tab(&self, panel: &str) -> Result<Arc<Tab>, String> {
        lock(&self.state).panels.get(panel).map(|(_, tab)| tab.clone()).ok_or_else(|| "el panel web no está abierto".into())
    }

    /// The panel is out of sight: no more pictures, and it is unloaded after [`HIDDEN_LIMIT`].
    /// `viewer` is the [`Viewer::id`] that leaves; `None`, whichever shows it.
    pub fn hide(&self, panel: &str, viewer: Option<&str>) {
        if let Ok(tab) = self.tab(panel) {
            let _ = tab.hide(viewer);
            self.sweep_later();
        }
    }

    /// Hides every panel: the window reloaded and will show again the ones it still has.
    pub fn hide_all(&self) {
        self.hide_of("");
    }

    /// Hides the panels whose id starts with `prefix`, of a client that does not come back with
    /// them: a clean session lasts no longer than the last of its pages.
    pub fn leave(&self, prefix: &str) {
        let had_resting = {
            let mut st = lock(&self.state);
            st.current.retain(|panel, _| !panel.starts_with(prefix));
            let before = st.resting.len();
            st.resting.retain(|panel, _| !panel.starts_with(prefix));
            st.resting.len() != before
        };
        self.hide_of(prefix);
        if had_resting {
            self.sweep_later();
        }
    }

    /// Hides the panels whose id starts with `prefix`.
    pub fn hide_of(&self, prefix: &str) {
        let panels: Vec<String> = lock(&self.state).panels.keys().filter(|panel| panel.starts_with(prefix)).cloned().collect();
        for panel in panels {
            self.hide(&panel, None);
        }
    }

    pub fn close(&self, panel: &str) {
        let _guard = lock(&self.lifecycle);
        // Opened again meanwhile, by a later turn of the user.
        if lock(&self.state).current.contains_key(panel) {
            return;
        }
        self.drop_panel(panel);
        self.stop_unused();
    }

    /// Unloads now the panels of who left: nobody can come back to them.
    fn drop_left(&self) {
        let left: Vec<String> = {
            let st = lock(&self.state);
            st.panels.keys().filter(|panel| !st.current.contains_key(*panel)).cloned().collect()
        };
        for panel in left {
            self.drop_panel(&panel);
        }
    }

    fn drop_panel(&self, panel: &str) {
        let mut st = lock(&self.state);
        st.resting.remove(panel);
        if let Some((key, tab)) = st.panels.remove(panel) {
            match st.browsers.get(&key) {
                Some(browser) => browser.close_tab(&tab),
                None => tab.close(),
            }
        }
    }

    /// Stops the browsers without panels. The caller holds `lifecycle`.
    fn stop_unused(&self) {
        let unused: Vec<Arc<Browser>> = {
            let mut st = lock(&self.state);
            let State { browsers, panels, resting, .. } = &mut *st;
            let keys: Vec<Key> = browsers.keys().filter(|key| !panels.values().map(|(k, _)| k).chain(resting.values()).any(|k| k == *key)).cloned().collect();
            keys.iter().filter_map(|key| browsers.remove(key)).collect()
        };
        for browser in unused {
            browser.stop("closed");
        }
    }

    /// Runs only while something is hidden, sleeping until the next panel is due.
    fn sweep_later(&self) {
        if std::mem::replace(&mut lock(&self.state).sweeping, true) {
            return;
        }
        let me = self.me.clone();
        std::thread::spawn(move || {
            while let Some(wait) = me.upgrade().and_then(|pool| pool.sweep(HIDDEN_LIMIT)) {
                std::thread::sleep(wait);
            }
        });
    }

    /// Unloads the panels hidden for `limit` and says how long until the next one; `None` (and no
    /// longer sweeping) when none is hidden.
    fn sweep(&self, limit: Duration) -> Option<Duration> {
        let _guard = lock(&self.lifecycle);
        let hidden: Vec<(String, Duration)> = lock(&self.state).panels.iter().filter_map(|(id, (_, tab))| Some((id.clone(), tab.hidden_since()?.elapsed()))).collect();
        for (panel, _) in hidden.iter().filter(|(_, age)| *age >= limit) {
            let key = lock(&self.state).panels.get(panel).map(|(key, _)| key.clone());
            self.drop_panel(panel);
            let mut st = lock(&self.state);
            if let Some(key) = key.filter(|(_, profile)| is_temporary(profile) && st.current.contains_key(panel)) {
                st.resting.insert(panel.clone(), key);
            }
        }
        self.stop_unused();
        let mut st = lock(&self.state);
        let next = st.panels.values().filter_map(|(_, tab)| tab.hidden_since()).map(|since| limit.saturating_sub(since.elapsed())).min();
        st.sweeping = next.is_some();
        next.map(|wait| wait.max(Duration::from_millis(100)))
    }

    /// Opens a normal window of the browser on a capy profile, to sign in by hand, and waits until
    /// it is closed. The panels of that profile are unloaded meanwhile: they share its folder.
    pub fn sign_in(&self, browser: &str, profile: &str, url: &str) -> Result<(), String> {
        if is_temporary(profile) {
            return Err("una sesión limpia no guarda el inicio de sesión: elige un perfil".into());
        }
        if !is_panel_url(url) {
            return Err("solo se abren direcciones https o http locales".into());
        }
        let (entry, bin) = installed(browser)?;
        let key: Key = (browser.into(), profile.into());
        if !lock(&self.state).signing_in.insert(key.clone()) {
            return Err(format!("ya hay una ventana abierta para iniciar sesión en el perfil «{profile}»"));
        }
        let _signing = SigningIn { pool: self, key: &key };
        let (mut child, dir) = {
            let _guard = lock(&self.lifecycle);
            let running = {
                let mut st = lock(&self.state);
                st.panels.retain(|_, (k, _)| *k != key);
                st.browsers.remove(&key)
            };
            if let Some(running) = running {
                running.stop("signIn");
            }
            let dir = open_profile(&self.root, &key)?;
            let mut cmd = Command::new(bin);
            cmd.args(base_args(&dir.path)).args(["--disable-background-mode", "--new-window", "--", url]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            crate::env::scrub_agent_markers(&mut cmd);
            inherit(&mut cmd, &dir.lock);
            (cmd.spawn().map_err(|e| format!("no se pudo abrir {}: {e}", entry.name))?, dir)
        };
        let _ = child.wait();
        drop(dir);
        Ok(())
    }
}

/// Marks a profile while its sign-in window is open, however that ends.
struct SigningIn<'a> {
    pool: &'a Pool,
    key: &'a Key,
}

impl Drop for SigningIn<'_> {
    fn drop(&mut self) {
        lock(&self.pool.state).signing_in.remove(self.key);
    }
}

impl Pool {
    /// capy is closing: close every browser, which saves the profiles and deletes the clean ones.
    pub fn shutdown(&self) {
        let _guard = lock(&self.lifecycle);
        {
            let mut st = lock(&self.state);
            st.closed = true;
            st.panels.clear();
            st.resting.clear();
        }
        self.stop_unused();
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests;
