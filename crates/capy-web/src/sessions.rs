//! Who is connected and with what (D75): each linked browser has its own token and its own key for
//! plugin files and uploads, and all of it ends when it is revoked, from any process.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use capy_core::web_devices::{Devices, Stamp};
use notify::{RecursiveMode, Watcher};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{ct_eq, generate_token};
use crate::state::{lock, WebState, WsClientId, WsOut};

/// How often a linked browser that sends nothing is checked, in case what watches the list missed a change.
const CHECK_EVERY: Duration = Duration::from_secs(30);
/// The same when nothing watches it: a system has few watchers, and other programs can take them all.
const CHECK_UNWATCHED_EVERY: Duration = Duration::from_secs(2);

/// The first message of a page. An older one only sends `token` or `otk`.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Credentials {
    #[serde(rename = "type")]
    pub kind: String,
    token: Option<String>,
    otk: Option<String>,
    #[serde(rename = "deviceToken")]
    device_token: Option<String>,
    device: Option<Introduced>,
}

/// A page that asks for a token of its own.
#[derive(Deserialize)]
struct Introduced {
    #[serde(default)]
    name: String,
}

/// Set once, when that browser has to leave.
pub type Leaving = Arc<OnceLock<Denied>>;

/// Why a page is turned away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Denied {
    Token,
    Revoked,
    /// The list of devices cannot be read: nobody enters with a token of their own.
    Unreadable,
}

impl Denied {
    pub fn message(self) -> String {
        let reason = match self {
            Denied::Token => "token",
            Denied::Revoked => "revoked",
            Denied::Unreadable => "unreadable",
        };
        json!({ "type": "denied", "reason": reason }).to_string()
    }
}

pub struct SignedIn {
    pub device: Option<String>,
    /// It was linked now.
    pub is_new: bool,
    /// What its `hello` has besides the usual.
    pub extra: Value,
}

struct Session {
    device: String,
    tx: Sender<WsOut>,
    leaving: Leaving,
}

/// The connections of linked browsers, and the keys of this run.
#[derive(Default)]
struct Open {
    sessions: HashMap<WsClientId, Session>,
    /// By device. None: those that entered with the token of the run.
    keys: HashMap<Option<String>, String>,
    /// Of the list that was last compared with them.
    stamp: Option<Stamp>,
}

pub struct Sessions {
    pub devices: Arc<Devices>,
    open: Arc<Mutex<Open>>,
    /// None: the system has no more watchers to give.
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    /// The folder of the list tells its changes. Without it, each connection looks often.
    is_watched: AtomicBool,
}

impl Sessions {
    pub fn new(devices: Arc<Devices>) -> Self {
        let open: Arc<Mutex<Open>> = Arc::default();
        let (seen, list) = (open.clone(), devices.clone());
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            // Reading the list is an event too. An error may hide a change.
            if event.map_or(true, |event| !event.kind.is_access()) {
                end_revoked(&seen, &list, true);
            }
        });
        Self { devices, open, watcher: Mutex::new(watcher.ok()), is_watched: AtomicBool::new(false) }
    }

    /// Each time: the user may have deleted the folder, and with it what was watched.
    fn watch(&self) -> Result<(), String> {
        let folder = self.devices.folder()?;
        let is_watched = lock(&self.watcher).as_mut().is_some_and(|watcher| watcher.watch(folder, RecursiveMode::NonRecursive).is_ok());
        self.is_watched.store(is_watched, Ordering::Relaxed);
        Ok(())
    }

    /// How long a connection can go on without [`Self::check`].
    pub fn check_every(&self) -> Duration {
        if self.is_watched.load(Ordering::Relaxed) { CHECK_EVERY } else { CHECK_UNWATCHED_EVERY }
    }

    /// Asked before each thing that a linked browser does, and now and then. What watches the folder
    /// makes revoking quick, but it can miss a change, for example if the user moves the folder.
    pub fn check(&self) {
        end_revoked(&self.open, &self.devices, false);
    }

    /// The device that connects now.
    pub fn add(&self, id: WsClientId, device: &str, tx: Sender<WsOut>) -> Leaving {
        let leaving = Leaving::default();
        lock(&self.open).sessions.insert(id, Session { device: device.into(), tx, leaving: leaving.clone() });
        // It may have been revoked since its token was read.
        end_revoked(&self.open, &self.devices, true);
        leaving
    }

    pub fn remove(&self, id: WsClientId) {
        let session = lock(&self.open).sessions.remove(&id);
        if let Some(session) = session {
            let _ = self.devices.touch(&session.device);
        }
    }

    /// The same one each time that it connects in this run, or its page would have to load again.
    pub fn key(&self, device: Option<&str>) -> String {
        lock(&self.open).keys.entry(device.map(str::to_owned)).or_insert_with(|| generate_token()[..32].to_owned()).clone()
    }

    pub fn is_key(&self, key: &str) -> bool {
        let owner = || lock(&self.open).keys.iter().fold(None, |found, (owner, one)| if ct_eq(key, one) { Some(owner.clone()) } else { found });
        match owner() {
            // The disk is not read for somebody who only guesses.
            None => false,
            Some(None) => true,
            Some(Some(_)) => {
                self.check();
                owner().is_some()
            }
        }
    }
}

/// Also when the list cannot be read: better closed than open to one that was revoked. Without `always`,
/// only if its file is another.
fn end_revoked(open: &Mutex<Open>, devices: &Devices, always: bool) {
    // Kept while it reads: one that is linked meanwhile would be missing in what was read.
    let mut open = lock(open);
    if open.sessions.is_empty() && open.keys.keys().all(Option::is_none) {
        return;
    }
    let stamp = devices.stamp();
    if !always && stamp.is_some() && stamp == open.stamp {
        return;
    }
    let (linked, why) = match devices.ids() {
        Ok(linked) => (linked, Denied::Revoked),
        Err(_) => (vec![], Denied::Unreadable),
    };
    // If it changed meanwhile, what was read may be of any of the two.
    open.stamp = stamp.filter(|_| devices.stamp() == stamp);
    open.keys.retain(|device, _| device.as_ref().is_none_or(|device| linked.contains(device)));
    for session in open.sessions.values().filter(|session| !linked.contains(&session.device)) {
        let _ = session.leaving.set(why);
        // Only to wake its connection, which then sees it.
        let _ = session.tx.send(WsOut::Text(json!({ "type": "bye" }).to_string()));
    }
}

/// A page enters with its own token, or with the one of the run or a one-time code. With these two it
/// is given a token of its own if it asks for it. One that the user revoked needs a code.
pub fn sign_in(state: &WebState, run_token: &str, origin: &str, sent: Credentials) -> Result<SignedIn, Denied> {
    // A browser writes it always the same way; another program may not.
    let origin = capy_core::tunnel::origin_of(origin).unwrap_or_default();
    let sessions = state.sessions();
    let mut denied = Denied::Token;
    let mut is_revoked = false;
    // Spent in any case: a page that is already linked brings it too.
    let brought_code = sent.otk.is_some();
    let has_code = sent.otk.is_some_and(|code| state.take_otk(&code));
    if let Some(token) = &sent.device_token {
        match sessions.watch().and_then(|()| sessions.devices.find(token, &origin)) {
            Ok(Some(device)) => {
                let _ = sessions.devices.touch(&device);
                return Ok(SignedIn { extra: json!({ "device": { "id": device } }), device: Some(device), is_new: false });
            }
            Ok(None) => {
                denied = Denied::Revoked;
                is_revoked = sessions.devices.is_revoked(token).unwrap_or(true);
            }
            Err(e) => {
                eprintln!("capy-web: {e}");
                denied = Denied::Unreadable;
            }
        }
    }
    if !has_code && !sent.token.as_deref().is_some_and(|token| ct_eq(token, run_token)) {
        // What the user pasted or scanned now matters more than the token that the browser kept.
        return Err(if sent.token.is_some() || brought_code { Denied::Token } else { denied });
    }
    // It may have kept the address. A code is new, and only the user gives it.
    if is_revoked && !has_code {
        return Err(Denied::Revoked);
    }
    if !is_lasting(&origin) {
        // Who entered with a code has nothing else to come back with. Closing the tunnel ends it.
        return Ok(SignedIn { device: None, is_new: false, extra: if has_code { json!({ "token": run_token }) } else { json!({}) } });
    }
    // Who enters with a code is always in the list, also if it does not say what it is.
    let name = match sent.device {
        Some(device) => device.name,
        None if has_code => String::new(),
        None => return Ok(SignedIn { device: None, is_new: false, extra: json!({}) }),
    };
    match sessions.watch().and_then(|()| sessions.devices.link(&name, &origin)) {
        Ok(linked) => Ok(SignedIn { extra: json!({ "device": { "id": linked.id, "token": linked.token } }), device: Some(linked.id), is_new: true }),
        // It can go on now, and will need another code to come back.
        Err(e) => Ok(SignedIn { device: None, is_new: false, extra: json!({ "deviceError": e }) }),
    }
}

/// The address of a quick tunnel never comes back, so neither would the device.
fn is_lasting(origin: &str) -> bool {
    let host = capy_core::tunnel::host_of_origin(origin).unwrap_or_default();
    !capy_core::tunnel::is_quick_host(host.split(':').next().unwrap_or_default().trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_watchers_it_looks_at_the_list_often_and_still_ends_a_revoked_browser() {
        let dir = std::env::temp_dir().join(format!("capy-web-unwatched-{}", std::process::id()));
        let devices = Arc::new(Devices::new(&dir));
        let linked = devices.link("phone", "https://capy.example.com").unwrap();
        let sessions = Sessions::new(devices.clone());
        sessions.watch().unwrap();
        assert_eq!(sessions.check_every(), CHECK_EVERY);
        *lock(&sessions.watcher) = None;
        sessions.watch().unwrap();
        assert_eq!(sessions.check_every(), CHECK_UNWATCHED_EVERY);
        let (tx, _rx) = std::sync::mpsc::channel();
        let leaving = sessions.add(1, &linked.id, tx);
        assert!(leaving.get().is_none());
        devices.revoke(&linked.id).unwrap();
        sessions.check();
        assert_eq!(leaving.get(), Some(&Denied::Revoked));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
