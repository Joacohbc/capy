//! Who is connected and with what (D75): each linked browser has its own token and its own key for
//! plugin files and uploads, and all of it ends when it is revoked, from any process.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use capy_core::web_devices::Devices;
use notify::{RecursiveMode, Watcher};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{ct_eq, generate_token};
use crate::state::{lock, WebState, WsClientId, WsOut};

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

/// Why a page is turned away. It only forgets its token with `revoked`.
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
    /// What its `hello` has besides the usual.
    pub extra: Value,
}

struct Session {
    device: String,
    tx: Sender<WsOut>,
    is_over: Arc<AtomicBool>,
}

/// The connections of linked browsers, and the keys of this run.
#[derive(Default)]
struct Open {
    sessions: HashMap<WsClientId, Session>,
    /// By device. None: those that entered with the token of the run.
    keys: HashMap<Option<String>, String>,
}

pub struct Sessions {
    pub devices: Arc<Devices>,
    open: Arc<Mutex<Open>>,
    /// None: a revoked browser would not be noticed, so none enters with its own token.
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
}

impl Sessions {
    pub fn new(devices: Arc<Devices>) -> Self {
        let open: Arc<Mutex<Open>> = Arc::default();
        let (seen, list) = (open.clone(), devices.clone());
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            // Reading the list is an event too.
            if event.is_ok_and(|event| !event.kind.is_access()) {
                end_revoked(&seen, &list);
            }
        });
        Self { devices, open, watcher: Mutex::new(watcher.ok()) }
    }

    /// Each time: the user may have deleted the folder, and with it what was watched.
    fn watch(&self) -> Result<(), String> {
        let folder = self.devices.folder()?;
        let mut watcher = lock(&self.watcher);
        let watcher = watcher.as_mut().ok_or("no se puede vigilar la lista de dispositivos")?;
        watcher.watch(folder, RecursiveMode::NonRecursive).map_err(|e| format!("no se puede vigilar la lista de dispositivos: {e}"))
    }

    /// The device that connects now. `is_over` turns true when it has to leave.
    pub fn add(&self, id: WsClientId, device: &str, tx: Sender<WsOut>) -> Arc<AtomicBool> {
        let is_over = Arc::new(AtomicBool::new(false));
        lock(&self.open).sessions.insert(id, Session { device: device.into(), tx, is_over: is_over.clone() });
        // It may have been revoked since its token was read.
        end_revoked(&self.open, &self.devices);
        is_over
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
        lock(&self.open).keys.values().fold(false, |found, one| ct_eq(key, one) | found)
    }
}

/// Also when the list cannot be read: better closed than open to one that was revoked.
fn end_revoked(open: &Mutex<Open>, devices: &Devices) {
    let linked = devices.ids().unwrap_or_default();
    let mut open = lock(open);
    open.keys.retain(|device, _| device.as_ref().is_none_or(|device| linked.contains(device)));
    for session in open.sessions.values().filter(|session| !linked.contains(&session.device)) {
        session.is_over.store(true, Ordering::SeqCst);
        // Only to wake its connection, which then sees `is_over`.
        let _ = session.tx.send(WsOut::Text(json!({ "type": "bye" }).to_string()));
    }
}

/// A page enters with its own token, or with the one of the run or a one-time code. With these two it
/// is given a token of its own if it asks for it.
pub fn sign_in(state: &WebState, run_token: &str, origin: &str, sent: Credentials) -> Result<SignedIn, Denied> {
    let sessions = state.sessions();
    let mut denied = Denied::Token;
    // Spent in any case: a page that is already linked brings it too.
    let has_code = sent.otk.is_some_and(|code| state.take_otk(&code));
    if let Some(token) = &sent.device_token {
        match sessions.watch().and_then(|()| sessions.devices.find(token, origin)) {
            Ok(Some(device)) => {
                let _ = sessions.devices.touch(&device);
                return Ok(SignedIn { device: Some(device), extra: json!({}) });
            }
            Ok(None) => denied = Denied::Revoked,
            Err(e) => {
                eprintln!("capy-web: {e}");
                denied = Denied::Unreadable;
            }
        }
    }
    if !has_code && !sent.token.is_some_and(|token| ct_eq(&token, run_token)) {
        return Err(denied);
    }
    // A page that entered with a code has nothing to come back with.
    let as_before = || if has_code { json!({ "token": run_token }) } else { json!({}) };
    let Some(device) = sent.device.filter(|_| is_lasting(origin)) else { return Ok(SignedIn { device: None, extra: as_before() }) };
    match sessions.watch().and_then(|()| sessions.devices.link(&device.name, origin)) {
        Ok(linked) => Ok(SignedIn { extra: json!({ "device": { "id": linked.id, "token": linked.token } }), device: Some(linked.id) }),
        Err(e) => {
            let mut extra = as_before();
            extra["deviceError"] = json!(e);
            Ok(SignedIn { device: None, extra })
        }
    }
}

/// The address of a quick tunnel never comes back, so neither would the device.
fn is_lasting(origin: &str) -> bool {
    !origin.strip_prefix("https://").is_some_and(capy_core::tunnel::is_quick_host)
}
