//! Who is connected and with what (D75): each linked browser has its own token and its own key for
//! plugin files and uploads, and all of it ends when it is revoked, from any process.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use capy_core::web_devices::{Devices, Found, Stamp};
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
    Expired,
    /// The list of devices cannot be read: nobody enters with a token of their own.
    Unreadable,
}

impl Denied {
    pub fn message(self) -> String {
        let reason = match self {
            Denied::Token => "token",
            Denied::Revoked => "revoked",
            Denied::Expired => "expired",
            Denied::Unreadable => "unreadable",
        };
        json!({ "type": "denied", "reason": reason }).to_string()
    }
}

pub struct SignedIn {
    pub device: Option<String>,
    /// Which token of the run was good when it entered.
    run: u64,
    /// It was linked now.
    pub is_new: bool,
    /// What its `hello` has besides the usual.
    pub extra: Value,
}

struct Session {
    /// None: it entered with the token of the run.
    device: Option<String>,
    run: u64,
    tx: Sender<WsOut>,
    leaving: Leaving,
}

/// The connections of the browsers, and the keys and the token of this run.
#[derive(Default)]
struct Open {
    sessions: HashMap<WsClientId, Session>,
    /// By device. None: those that entered with the token of the run.
    keys: HashMap<Option<String>, String>,
    /// Of the list that was last compared with them.
    stamp: Option<Stamp>,
    /// When the first token of those in the list ends.
    next_end: u64,
    /// None: nobody can enter with it yet.
    token: Option<String>,
    /// Another one with each token.
    run: u64,
    /// The one of the list. None: it could not be read yet.
    epoch: Option<Option<String>>,
}

type OnRenewed = Box<dyn Fn(&str) + Send + Sync>;

pub struct Sessions {
    pub devices: Arc<Devices>,
    open: Arc<Mutex<Open>>,
    /// Kept while it tells, so the last token told is the good one.
    on_renewed: Arc<Mutex<Option<OnRenewed>>>,
    /// None: the system has no more watchers to give.
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    /// The folder of the list tells its changes. Without it, each connection looks often.
    is_watched: AtomicBool,
}

impl Sessions {
    pub fn new(devices: Arc<Devices>) -> Self {
        let open: Arc<Mutex<Open>> = Arc::default();
        let on_renewed: Arc<Mutex<Option<OnRenewed>>> = Arc::default();
        let (seen, list, tell) = (open.clone(), devices.clone(), on_renewed.clone());
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            // Reading the list is an event too. An error may hide a change.
            if event.map_or(true, |event| !event.kind.is_access()) {
                end_revoked(&seen, &list, &tell, true);
            }
        });
        Self { devices, open, on_renewed, watcher: Mutex::new(watcher.ok()), is_watched: AtomicBool::new(false) }
    }

    /// Told the token now, and another one each time that the user revokes all.
    pub fn on_renewed(&self, tell: impl Fn(&str) + Send + Sync + 'static) {
        *lock(&self.on_renewed) = Some(Box::new(tell));
        tell_token(&self.open, &self.on_renewed);
    }

    /// The token of this run, or another if the user revoked that one in an earlier run. Also if the
    /// list cannot be read: it may say so.
    pub fn begin(&self, token: &str) {
        let mut open = lock(&self.open);
        open.epoch = self.devices.access().ok().map(|access| access.epoch);
        let is_revoked = self.devices.is_revoked(token).unwrap_or(true);
        open.token = Some(if is_revoked { generate_token() } else { token.to_owned() });
        open.stamp = None;
        drop(open);
        // After: what changes from now on is told, and what changed meanwhile is seen here.
        let _ = self.watch();
        self.check();
    }

    /// The token that is good now.
    pub fn run_token(&self) -> Option<String> {
        self.run().1
    }

    /// Which token of the run is good now. A one-time code ends with it too.
    pub fn run(&self) -> (u64, Option<String>) {
        self.check();
        let open = lock(&self.open);
        (open.run, open.token.clone())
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
        end_revoked(&self.open, &self.devices, &self.on_renewed, false);
    }

    /// The browser that connects now.
    pub fn add(&self, id: WsClientId, signed: &SignedIn, tx: Sender<WsOut>) -> Leaving {
        let leaving = Leaving::default();
        lock(&self.open).sessions.insert(id, Session { device: signed.device.clone(), run: signed.run, tx, leaving: leaving.clone() });
        // It may have been revoked since its token was read.
        end_revoked(&self.open, &self.devices, &self.on_renewed, true);
        leaving
    }

    pub fn remove(&self, id: WsClientId) {
        let session = lock(&self.open).sessions.remove(&id);
        if let Some(device) = session.and_then(|session| session.device) {
            let _ = self.devices.touch(&device);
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
            Some(_) => {
                self.check();
                owner().is_some()
            }
        }
    }
}

/// Also when the list cannot be read: better closed than open to one that was revoked. Without `always`,
/// only if its file is another or a token ended.
fn end_revoked(open_list: &Mutex<Open>, devices: &Devices, on_renewed: &Mutex<Option<OnRenewed>>, always: bool) {
    // Kept while it reads: one that is linked meanwhile would be missing in what was read.
    let mut open = lock(open_list);
    let stamp = devices.stamp();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    if !always && stamp.is_some() && stamp == open.stamp && now < open.next_end {
        return;
    }
    let access = devices.access();
    // If it changed meanwhile, what was read may be of any of the two.
    open.stamp = stamp.filter(|_| devices.stamp() == stamp);
    let (linked, is_read, renewed) = match access {
        Ok(access) => {
            let renewed = renew(&mut open, access.epoch);
            (access.devices, true, renewed)
        }
        Err(_) => (vec![], false, None),
    };
    open.next_end = linked.iter().map(|&(_, ends)| ends).filter(|&ends| ends > now).min().unwrap_or(u64::MAX);
    let why = |device: &str| match linked.iter().find(|(id, _)| id == device) {
        Some(&(_, ends)) if now < ends => None,
        Some(_) => Some(Denied::Expired),
        None if is_read => Some(Denied::Revoked),
        None => Some(Denied::Unreadable),
    };
    open.keys.retain(|device, _| device.as_deref().is_none_or(|device| why(device).is_none()));
    for session in open.sessions.values() {
        let why = match &session.device {
            Some(device) => why(device),
            None => (session.run != open.run).then_some(Denied::Revoked),
        };
        if let Some(why) = why {
            let _ = session.leaving.set(why);
            // Only to wake its connection, which then sees it.
            let _ = session.tx.send(WsOut::Text(json!({ "type": "bye" }).to_string()));
        }
    }
    drop(open);
    if let Some(old) = renewed {
        if let Err(e) = devices.block(&old) {
            eprintln!("capy-web: {e}");
        }
        tell_token(open_list, on_renewed);
    }
}

fn tell_token(open: &Mutex<Open>, on_renewed: &Mutex<Option<OnRenewed>>) {
    let tell = lock(on_renewed);
    let token = lock(open).token.clone();
    if let Some((tell, token)) = tell.as_ref().zip(token) {
        tell(&token);
    }
}

/// The user revoked all: another token for this run. Gives the one of before.
fn renew(open: &mut Open, epoch: Option<String>) -> Option<String> {
    // If it could not be read until now, whether it changed is not known.
    let before = open.epoch.replace(epoch).unwrap_or_default();
    if Some(before) == open.epoch {
        return None;
    }
    open.run += 1;
    open.keys.clear();
    open.token.replace(generate_token())
}

/// A page enters with its own token, or with the one of the run or a one-time code. With these two it
/// is given a token of its own if it asks for it. One that the user revoked needs a code.
pub fn sign_in(state: &WebState, origin: &str, sent: Credentials) -> Result<SignedIn, Denied> {
    // A browser writes it always the same way; another program may not.
    let origin = capy_core::tunnel::origin_of(origin).unwrap_or_default();
    let sessions = state.sessions();
    let (run, run_token) = sessions.run();
    let mut denied = Denied::Token;
    // Spent in any case: a page that is already linked brings it too.
    let brought_code = sent.otk.is_some();
    let has_code = sent.otk.is_some_and(|code| state.take_otk(&code, run));
    let mut needs_code = false;
    if let Some(token) = &sent.device_token {
        match sessions.watch().and_then(|()| sessions.devices.find(token, &origin)) {
            Ok(Found::Device(device)) => {
                let _ = sessions.devices.touch(&device);
                return Ok(SignedIn { extra: json!({ "device": { "id": device } }), device: Some(device), run, is_new: false });
            }
            Ok(Found::Expired) => denied = Denied::Expired,
            Ok(Found::Unknown) => denied = Denied::Revoked,
            Ok(Found::Revoked) => (denied, needs_code) = (Denied::Revoked, true),
            // It may be one that was revoked.
            Err(e) => {
                eprintln!("capy-web: {e}");
                (denied, needs_code) = (Denied::Unreadable, true);
            }
        }
    }
    let has_token = sent.token.as_deref().zip(run_token.as_deref()).is_some_and(|(token, good)| ct_eq(token, good));
    if !has_code && !has_token {
        // What the user pasted or scanned now matters more than the token that the browser kept.
        return Err(if sent.token.is_some() || brought_code { Denied::Token } else { denied });
    }
    // It may have kept the address. A code is new, and only the user gives it.
    if needs_code && !has_code {
        return Err(denied);
    }
    let unlinked = |extra| Ok(SignedIn { device: None, run, is_new: false, extra });
    if !is_lasting(&origin) {
        // Who entered with a code has nothing else to come back with. Closing the tunnel ends it.
        return unlinked(if has_code { json!({ "token": run_token }) } else { json!({}) });
    }
    // Who enters with a code is always in the list, also if it does not say what it is.
    let name = match sent.device {
        Some(device) => device.name,
        None if has_code => String::new(),
        None => return unlinked(json!({})),
    };
    match sessions.watch().and_then(|()| sessions.devices.link(&name, &origin)) {
        // The user revoked all between both: that one was not in the list yet.
        Ok(linked) if sessions.run().0 != run => {
            let _ = sessions.devices.revoke(&linked.id);
            Err(Denied::Token)
        }
        Ok(linked) => Ok(SignedIn { extra: json!({ "device": { "id": linked.id, "token": linked.token } }), device: Some(linked.id), run, is_new: true }),
        // It can go on now, and will need another code to come back.
        Err(e) => unlinked(json!({ "deviceError": e })),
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
        let leaving = sessions.add(1, &SignedIn { device: Some(linked.id.clone()), run: 0, is_new: false, extra: json!({}) }, tx);
        assert!(leaving.get().is_none());
        devices.revoke(&linked.id).unwrap();
        sessions.check();
        assert_eq!(leaving.get(), Some(&Denied::Revoked));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
