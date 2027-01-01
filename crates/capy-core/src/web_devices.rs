//! The browsers that may open this machine with `capy-web` (D75). Each has a token of its own, which
//! is given once and kept here only as a hash. Several processes use the file: the window of capy and
//! each `capy-web`.

use std::fs::File;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::control::is_hidden;
use crate::private_file::{hex, random_hex, PrivateFile};
use crate::push::{self, Subscription};

pub use crate::private_file::Stamp;

pub const MAX_DEVICES: usize = 20;
/// Of the revoked ones, the last: each is 64 characters.
const MAX_REVOKED: usize = 500;
/// A token of a browser ends these days after it was given, used or not, if the user chose no other.
pub const DEFAULT_DAYS: u32 = 90;
pub const MAX_DAYS: u32 = 365;
const DAY: u64 = 24 * 60 * 60;
const MAX_NAME: usize = 60;
const MAX_ORIGIN: usize = 300;
const MAX_BYTES: u64 = 256 * 1024;
const VERSION: u32 = 1;
const FILE: &str = "devices.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Entry {
    id: String,
    name: String,
    /// SHA-256 of the token. It has 256 random bits: a slow hash would add nothing.
    hash: String,
    /// The only origin it is good for.
    origin: String,
    created: u64,
    seen: u64,
    /// Where its notices go (D76). It ends with the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    push: Option<Subscription>,
    /// Of a newer capy: another process of an older one can write this file too.
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    /// The private key that signs the notices: every subscription is tied to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    push_key: Option<String>,
    devices: Vec<Entry>,
    /// The hashes of the revoked ones, the newest last: they do not come back with the token of the run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    revoked: Vec<String>,
    /// Another one each time that the user revokes all: no token of the run from before is good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    epoch: Option<String>,
    /// How many a token lasts. Here and not in the settings: each `capy-web` already follows this
    /// list, and a settings file that cannot be read would change who enters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    days: Option<u32>,
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

impl Entry {
    fn ends(&self, days: u32) -> u64 {
        self.created.saturating_add(u64::from(days) * DAY)
    }

    fn is_live(&self, days: u32) -> bool {
        now() < self.ends(days)
    }
}

impl Stored {
    fn days(&self) -> u32 {
        self.days.unwrap_or(DEFAULT_DAYS).clamp(1, MAX_DAYS)
    }

    fn forget_ended(&mut self) {
        let days = self.days();
        self.devices.retain(|device| device.is_live(days));
    }

    fn block(&mut self, hashes: impl IntoIterator<Item = String>) {
        self.revoked.extend(hashes);
        self.revoked.drain(..self.revoked.len().saturating_sub(MAX_REVOKED));
    }
}

/// What a token of a browser is here.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Device(String),
    Expired,
    Revoked,
    /// Of another machine, or so old that it was forgotten.
    Unknown,
}

/// What decides who can go on.
pub struct Access {
    /// Each with when its token ends, in seconds since 1970.
    pub devices: Vec<(String, u64)>,
    pub epoch: Option<String>,
}

/// A device as the user sees it, without its hash.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub origin: String,
    /// Seconds since 1970.
    pub created: u64,
    pub seen: u64,
    /// When its token ends.
    pub ends: u64,
    /// The one that asks.
    pub is_this: bool,
    /// It gets notices, and also those of an agent that finished or waits.
    pub notices: bool,
    pub agent_notices: bool,
}

/// The token is not printed by mistake: it has no `Debug`.
pub struct Linked {
    pub id: String,
    pub token: String,
}

pub struct Devices {
    file: PrivateFile,
}

impl Devices {
    /// `state_dir` is capy's own, the same for every process.
    pub fn new(state_dir: &Path) -> Self {
        Self { file: PrivateFile::new(state_dir.join("web-devices"), FILE, "la lista de dispositivos", MAX_BYTES) }
    }

    /// What changes when one is linked or revoked. It exists after this call.
    pub fn folder(&self) -> Result<&Path, String> {
        self.file.folder()
    }

    pub fn list(&self, this: Option<&str>) -> Result<Vec<Device>, String> {
        let stored = self.read()?;
        let days = stored.days();
        let mut devices: Vec<Device> = stored
            .devices
            .into_iter()
            .map(|entry| (entry.ends(days), entry))
            .map(|(ends, Entry { id, name, origin, created, seen, push, .. })| Device {
                is_this: this == Some(id.as_str()),
                notices: push.is_some(),
                agent_notices: push.is_some_and(|push| push.agents),
                id,
                name,
                origin,
                created,
                seen,
                ends,
            })
            .collect();
        devices.sort_by(|a, b| b.seen.cmp(&a.seen).then_with(|| a.id.cmp(&b.id)));
        Ok(devices)
    }

    pub fn link(&self, name: &str, origin: &str) -> Result<Linked, String> {
        if origin.is_empty() || origin.len() > MAX_ORIGIN {
            return Err("la dirección del navegador no es válida".into());
        }
        let linked = Linked { id: random_hex(8)?, token: random_hex(32)? };
        self.change(|stored| {
            stored.forget_ended();
            let devices = &mut stored.devices;
            if devices.len() >= MAX_DEVICES {
                return Err(format!("ya hay {MAX_DEVICES} dispositivos vinculados: revoca alguno en Ajustes"));
            }
            let now = now();
            devices.push(Entry { id: linked.id.clone(), name: clean_name(name), hash: hash(&linked.token), origin: origin.into(), created: now, seen: now, push: None, other: Default::default() });
            Ok(true)
        })?;
        Ok(linked)
    }

    /// The device of a token, if it is good for that origin.
    pub fn find(&self, token: &str, origin: &str) -> Result<Found, String> {
        let wanted = hash(token);
        let stored = self.read()?;
        let days = stored.days();
        Ok(match stored.devices.into_iter().find(|device| device.hash == wanted && device.origin == origin) {
            Some(device) if device.is_live(days) => Found::Device(device.id),
            Some(_) => Found::Expired,
            None if stored.revoked.contains(&wanted) => Found::Revoked,
            None => Found::Unknown,
        })
    }

    /// Another one after each change, to know without reading the list whether it is the same. None: there is none.
    pub fn stamp(&self) -> Option<Stamp> {
        self.file.stamp()
    }

    pub fn access(&self) -> Result<Access, String> {
        let stored = self.read()?;
        let days = stored.days();
        Ok(Access { devices: stored.devices.into_iter().map(|device| (device.ends(days), device.id)).map(|(ends, id)| (id, ends)).collect(), epoch: stored.epoch })
    }

    /// It was used now.
    pub fn touch(&self, id: &str) -> Result<(), String> {
        self.change(|stored| Ok(stored.devices.iter_mut().find(|device| device.id == id).map(|device| device.seen = now()).is_some()))
    }

    /// One that is not there is already revoked.
    pub fn revoke(&self, id: &str) -> Result<(), String> {
        self.change(|stored| {
            let Some(at) = stored.devices.iter().position(|device| device.id == id) else { return Ok(false) };
            let device = stored.devices.remove(at);
            stored.block([device.hash]);
            Ok(true)
        })
    }

    pub fn days(&self) -> Result<u32, String> {
        Ok(self.read()?.days())
    }

    /// Also for those already linked, from when they were. One that ended does not come back.
    pub fn set_days(&self, days: u32) -> Result<(), String> {
        if !(1..=MAX_DAYS).contains(&days) {
            return Err(format!("el plazo debe ser de 1 a {MAX_DAYS} días"));
        }
        self.change(|stored| {
            stored.forget_ended();
            stored.days = Some(days);
            Ok(true)
        })
    }

    /// Every device, and with the epoch also the token and the codes of each `capy-web` that runs.
    pub fn revoke_all(&self) -> Result<(), String> {
        let epoch = random_hex(16)?;
        self.change(|stored| {
            let all = std::mem::take(&mut stored.devices);
            stored.block(all.into_iter().map(|device| device.hash));
            stored.epoch = Some(epoch);
            Ok(true)
        })
    }

    /// A token of a run that ended with its epoch: a fixed one would come back with the next start.
    pub fn block(&self, token: &str) -> Result<(), String> {
        self.change(|stored| {
            stored.block([hash(token)]);
            Ok(true)
        })
    }

    pub fn is_revoked(&self, token: &str) -> Result<bool, String> {
        Ok(self.read()?.revoked.contains(&hash(token)))
    }

    /// The public key a browser subscribes with. The private one is made the first time.
    pub fn push_key(&self) -> Result<String, String> {
        let is_good = |key: &Option<String>| key.as_deref().is_some_and(|key| push::public_key(key).is_ok());
        let mut key = self.read()?.push_key;
        if !is_good(&key) {
            self.change(|stored| {
                let is_new = !is_good(&stored.push_key);
                if is_new {
                    stored.push_key = Some(push::new_key()?);
                }
                key = stored.push_key.clone();
                Ok(is_new)
            })?;
        }
        push::public_key(&key.unwrap_or_default())
    }

    /// None: it wants no more notices. A device that was revoked meanwhile does not come back.
    pub fn subscribe(&self, id: &str, mut subscription: Option<Subscription>) -> Result<(), String> {
        if let Some(subscription) = &subscription {
            subscription.check()?;
        }
        self.change(|stored| {
            if !stored.devices.iter().any(|device| device.id == id) {
                return Err("este navegador ya no está vinculado".into());
            }
            let known = stored.devices.iter().find(|device| device.id == id).and_then(|device| device.push.as_ref());
            if let Some(subscription) = &mut subscription {
                // Nothing that the browser adds is kept.
                subscription.other = known.map(|old| old.other.clone()).unwrap_or_default();
            }
            for device in &mut stored.devices {
                // A browser that was linked again keeps its subscription: it is only of the last one.
                let is_taken = device.push.as_ref().zip(subscription.as_ref()).is_some_and(|(old, new)| old.endpoint == new.endpoint);
                if device.id == id || is_taken {
                    device.push = if device.id == id { subscription.clone() } else { None };
                }
            }
            Ok(true)
        })
    }

    /// The service says that this subscription ended. One that the browser made later stays.
    pub fn end_subscription(&self, id: &str, endpoint: &str) -> Result<(), String> {
        self.change(|stored| {
            let device = stored.devices.iter_mut().find(|device| device.id == id && device.push.as_ref().is_some_and(|push| push.endpoint == endpoint));
            Ok(device.map(|device| device.push = None).is_some())
        })
    }

    /// The private key and where the notices of a device go, as they are now.
    pub fn subscription(&self, id: &str) -> Result<Option<(String, Subscription)>, String> {
        let stored = self.read()?;
        let days = stored.days();
        let push = stored.devices.into_iter().find(|device| device.id == id && device.is_live(days)).and_then(|device| device.push);
        Ok(stored.push_key.zip(push))
    }

    /// Those that want a notice of an agent that finished, or one of the others.
    pub fn subscribed(&self, to_agents: bool) -> Result<Vec<String>, String> {
        let stored = self.read()?;
        let days = stored.days();
        let wants = |device: &Entry| device.is_live(days) && device.push.as_ref().is_some_and(|push| push.agents || !to_agents);
        Ok(stored.devices.into_iter().filter(wants).map(|device| device.id).collect())
    }

    fn read(&self) -> Result<Stored, String> {
        let Some(text) = self.file.read()? else { return Ok(Stored { version: VERSION, push_key: None, devices: vec![], revoked: vec![], epoch: None, days: None, other: Default::default() }) };
        // Never replaced: it may be of a newer capy, or the user can correct it.
        serde_json::from_str(&text).ok().filter(|stored: &Stored| stored.version == VERSION).ok_or_else(|| format!("no se pudo leer la lista de dispositivos ({}): corrige o borra ese archivo", self.file.path().display()))
    }

    /// `edit` tells whether there is something to save.
    fn change(&self, edit: impl FnOnce(&mut Stored) -> Result<bool, String>) -> Result<(), String> {
        let _turn: File = self.file.lock()?;
        let mut stored = self.read()?;
        if !edit(&mut stored)? {
            return Ok(());
        }
        self.file.write(&serde_json::to_vec_pretty(&stored).map_err(|e| e.to_string())?)
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

fn hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// The browser says it: one short line, without characters that are not seen or turn the text.
fn clean_name(name: &str) -> String {
    let shown: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|&c| !is_hidden(c) && !matches!(c, '\u{200c}' | '\u{200d}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    let line: String = shown.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME).collect();
    if line.is_empty() { "Dispositivo".into() } else { line.trim_end().into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    const HOME: &str = "https://capy.example.com";

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("capy-devices-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
        fn devices(&self) -> Devices {
            Devices::new(&self.0)
        }
        fn file(&self) -> PathBuf {
            self.0.join("web-devices").join(FILE)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn what_a_newer_capy_wrote_stays() {
        let dir = Dir::new("newer");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        let mut stored: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.file()).unwrap()).unwrap();
        stored["later"] = 1.into();
        stored["devices"][0]["colour"] = "red".into();
        fs::write(dir.file(), stored.to_string()).unwrap();
        dir.devices().link("Firefox", HOME).unwrap();
        let kept: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.file()).unwrap()).unwrap();
        let of_linked = kept["devices"].as_array().unwrap().iter().find(|device| device["id"] == *linked.id).unwrap();
        assert_eq!((&kept["later"], &of_linked["colour"]), (&1.into(), &"red".into()));
    }

    #[test]
    fn a_device_enters_with_its_token_only_from_where_it_was_linked() {
        let dir = Dir::new("enter");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        let again = dir.devices();
        assert_eq!(again.find(&linked.token, HOME).unwrap(), Found::Device(linked.id.clone()));
        for (token, origin) in [(linked.token.as_str(), "http://capy.example.com"), (linked.token.as_str(), "https://capy.example.com.evil.com"), (linked.id.as_str(), HOME), ("", HOME)] {
            assert_eq!(again.find(token, origin).unwrap(), Found::Unknown, "{origin}");
        }
        again.revoke(&linked.id).unwrap();
        again.revoke(&linked.id).unwrap();
        assert_eq!(again.find(&linked.token, HOME).unwrap(), Found::Revoked);
    }

    #[test]
    fn remembers_the_last_that_were_revoked() {
        let dir = Dir::new("revoked");
        let devices = dir.devices();
        let (first, kept) = (devices.link("first", HOME).unwrap(), devices.link("kept", HOME).unwrap());
        devices.revoke(&first.id).unwrap();
        assert!(dir.devices().is_revoked(&first.token).unwrap());
        assert!(!devices.is_revoked(&kept.token).unwrap() && !devices.is_revoked("unknown").unwrap());
        devices
            .change(|stored| {
                stored.block((1..MAX_REVOKED).map(|n| format!("{n:064x}")));
                Ok(true)
            })
            .unwrap();
        assert!(devices.is_revoked(&first.token).unwrap());
        devices.revoke(&kept.id).unwrap();
        assert!(devices.is_revoked(&kept.token).unwrap() && !devices.is_revoked(&first.token).unwrap());
        assert!(fs::metadata(dir.file()).unwrap().len() < MAX_BYTES / 2);
    }

    fn age(devices: &Devices, id: &str, seconds: u64) {
        devices
            .change(|stored| {
                stored.devices.iter_mut().find(|device| device.id == id).unwrap().created = now() - seconds;
                Ok(true)
            })
            .unwrap();
    }

    #[test]
    fn the_user_chooses_how_long_a_token_lasts() {
        let dir = Dir::new("days");
        let devices = dir.devices();
        assert_eq!(devices.days().unwrap(), DEFAULT_DAYS);
        let linked = devices.link("Chrome", HOME).unwrap();
        age(&devices, &linked.id, 10 * DAY);
        devices.set_days(11).unwrap();
        assert_eq!(dir.devices().days().unwrap(), 11);
        assert_eq!(devices.find(&linked.token, HOME).unwrap(), Found::Device(linked.id.clone()));
        devices.set_days(10).unwrap();
        assert_eq!(devices.find(&linked.token, HOME).unwrap(), Found::Expired);
        devices.set_days(MAX_DAYS).unwrap();
        assert_eq!(devices.find(&linked.token, HOME).unwrap(), Found::Unknown, "it does not come back");
        assert!(devices.set_days(0).is_err() && devices.set_days(MAX_DAYS + 1).is_err());
        devices.revoke_all().unwrap();
        assert_eq!(devices.days().unwrap(), MAX_DAYS);
        // Written by hand.
        for (written, used) in [(0, 1), (9999, MAX_DAYS)] {
            fs::write(dir.file(), format!(r#"{{"version":1,"devices":[],"days":{written}}}"#)).unwrap();
            assert_eq!(devices.days().unwrap(), used);
        }
    }

    #[test]
    fn a_token_ends_and_another_can_be_given() {
        let dir = Dir::new("ends");
        let devices = dir.devices();
        let (old, recent) = (devices.link("old", HOME).unwrap(), devices.link("recent", HOME).unwrap());
        devices.subscribe(&old.id, Some(push::tests::subscription("https://fcm.googleapis.com/fcm/send/old"))).unwrap();
        devices.push_key().unwrap();
        age(&devices, &old.id, u64::from(DEFAULT_DAYS) * DAY);
        age(&devices, &recent.id, u64::from(DEFAULT_DAYS) * DAY - 60);
        devices.touch(&old.id).unwrap();
        assert_eq!(devices.find(&old.token, HOME).unwrap(), Found::Expired, "using it does not make it last");
        assert_eq!(devices.find(&recent.token, HOME).unwrap(), Found::Device(recent.id));
        assert!(devices.subscription(&old.id).unwrap().is_none() && devices.subscribed(false).unwrap().is_empty());
        devices.link("new", HOME).unwrap();
        assert_eq!(devices.list(None).unwrap().len(), 2, "it makes room");
        assert!(!devices.is_revoked(&old.token).unwrap(), "the user did not put it out");
    }

    #[test]
    fn revoking_all_leaves_none_and_changes_the_epoch() {
        let dir = Dir::new("all");
        let devices = dir.devices();
        let linked = [devices.link("a", HOME).unwrap(), devices.link("b", HOME).unwrap()];
        let key = devices.push_key().unwrap();
        assert_eq!(devices.access().unwrap().epoch, None);
        devices.revoke_all().unwrap();
        let first = devices.access().unwrap();
        assert!(first.devices.is_empty() && first.epoch.is_some());
        assert!(linked.iter().all(|device| devices.find(&device.token, HOME).unwrap() == Found::Revoked));
        devices.revoke_all().unwrap();
        assert_ne!(devices.access().unwrap().epoch, first.epoch);
        assert_eq!(devices.push_key().unwrap(), key);
    }

    #[test]
    fn the_file_is_private_and_has_no_token() {
        let dir = Dir::new("private");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        let text = fs::read_to_string(dir.file()).unwrap();
        assert!(!text.contains(&linked.token));
        assert_eq!(linked.token.len(), 64);
        assert_eq!(fs::metadata(dir.file()).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(dir.file().parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        let shown = serde_json::to_string(&dir.devices().list(Some(&linked.id)).unwrap()).unwrap();
        assert!(!shown.contains("hash") && shown.contains("\"isThis\":true"), "{shown}");
    }

    #[test]
    fn a_broken_file_lets_nobody_in_and_stays_as_it_is() {
        let dir = Dir::new("broken");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        for text in ["{ not json", r#"{"version":2,"devices":[]}"#] {
            fs::write(dir.file(), text).unwrap();
            let devices = dir.devices();
            assert!(devices.find(&linked.token, HOME).is_err());
            assert!(devices.list(None).is_err() && devices.link("x", HOME).is_err() && devices.revoke(&linked.id).is_err() && devices.touch(&linked.id).is_err());
            assert_eq!(fs::read_to_string(dir.file()).unwrap(), text);
        }
    }

    #[test]
    fn its_folder_is_never_a_link_and_is_closed_to_others() {
        let (dir, outside) = (Dir::new("link"), Dir::new("outside"));
        fs::create_dir_all(&dir.0).unwrap();
        fs::create_dir_all(&outside.0).unwrap();
        std::os::unix::fs::symlink(&outside.0, dir.0.join("web-devices")).unwrap();
        assert!(dir.devices().link("x", HOME).is_err());
        assert!(dir.devices().access().is_err());
        assert_eq!(fs::read_dir(&outside.0).unwrap().count(), 0);
        fs::remove_file(dir.0.join("web-devices")).unwrap();
        fs::create_dir(dir.0.join("web-devices")).unwrap();
        fs::set_permissions(dir.0.join("web-devices"), fs::Permissions::from_mode(0o755)).unwrap();
        dir.devices().link("x", HOME).unwrap();
        assert_eq!(fs::metadata(dir.0.join("web-devices")).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn refuses_one_too_many_and_drops_none() {
        let dir = Dir::new("many");
        let first = dir.devices().link("first", HOME).unwrap();
        for _ in 1..MAX_DEVICES {
            dir.devices().link("more", HOME).unwrap();
        }
        assert!(dir.devices().link("last", HOME).is_err_and(|e| e.contains("20")));
        assert!(dir.devices().find(&first.token, HOME).unwrap() != Found::Unknown);
    }

    #[test]
    fn changes_made_at_once_are_all_kept() {
        let dir = Dir::new("once");
        let old: Vec<String> = (0..8).map(|_| dir.devices().link("old", HOME).unwrap().id).collect();
        std::thread::scope(|scope| {
            for id in &old {
                scope.spawn(|| dir.devices().revoke(id).unwrap());
                scope.spawn(|| dir.devices().link("new", HOME).unwrap());
            }
        });
        let names: Vec<String> = dir.devices().list(None).unwrap().into_iter().map(|device| device.name).collect();
        assert_eq!(names, vec!["new"; 8]);
    }

    #[test]
    fn using_one_that_was_revoked_does_not_bring_it_back() {
        let dir = Dir::new("touch");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        dir.devices().revoke(&linked.id).unwrap();
        dir.devices().touch(&linked.id).unwrap();
        assert!(dir.devices().access().unwrap().devices.is_empty());
    }

    #[test]
    fn the_notices_of_a_device_end_with_it() {
        let dir = Dir::new("push");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        let key = dir.devices().push_key().unwrap();
        assert_eq!(dir.devices().push_key().unwrap(), key);
        let subscription = push::tests::subscription("https://fcm.googleapis.com/fcm/send/a");
        dir.devices().subscribe(&linked.id, Some(subscription.clone())).unwrap();
        assert!(dir.devices().list(None).unwrap()[0].notices);
        dir.devices().touch(&linked.id).unwrap();
        assert!(dir.devices().subscription(&linked.id).unwrap().is_some());
        dir.devices().end_subscription(&linked.id, "https://fcm.googleapis.com/fcm/send/older").unwrap();
        assert!(dir.devices().subscription(&linked.id).unwrap().is_some());

        dir.devices().revoke(&linked.id).unwrap();
        assert!(dir.devices().subscription(&linked.id).unwrap().is_none());
        assert!(!fs::read_to_string(dir.file()).unwrap().contains("fcm.googleapis.com"));
        assert!(dir.devices().subscribe(&linked.id, Some(subscription)).is_err());
        assert!(dir.devices().access().unwrap().devices.is_empty());
    }

    #[test]
    fn a_list_of_before_the_notices_is_read() {
        let dir = Dir::new("before");
        let linked = dir.devices().link("Chrome", HOME).unwrap();
        assert!(!fs::read_to_string(dir.file()).unwrap().contains("push"));
        assert_eq!(dir.devices().find(&linked.token, HOME).unwrap(), Found::Device(linked.id));
    }

    #[test]
    fn a_browser_linked_again_gets_each_notice_once_and_none_when_it_is_revoked() {
        let dir = Dir::new("again");
        let devices = dir.devices();
        let (old, new) = (devices.link("Chrome", HOME).unwrap(), devices.link("Chrome", HOME).unwrap());
        let push = push::tests::subscription("https://fcm.googleapis.com/fcm/send/same");
        devices.subscribe(&old.id, Some(push.clone())).unwrap();
        devices.subscribe(&new.id, Some(push)).unwrap();
        assert_eq!(devices.subscribed(false).unwrap(), vec![new.id.clone()]);
        devices.revoke(&new.id).unwrap();
        assert!(devices.subscribed(false).unwrap().is_empty());
    }

    #[test]
    fn what_a_newer_capy_wrote_in_a_subscription_stays_and_what_the_browser_adds_does_not() {
        let dir = Dir::new("newer-push");
        let devices = dir.devices();
        let linked = devices.link("Chrome", HOME).unwrap();
        let push = push::tests::subscription("https://fcm.googleapis.com/fcm/send/same");
        devices.subscribe(&linked.id, Some(push.clone())).unwrap();
        let mut stored: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.file()).unwrap()).unwrap();
        stored["devices"][0]["push"]["quiet"] = true.into();
        fs::write(dir.file(), stored.to_string()).unwrap();
        let other = serde_json::from_str(r#"{"junk":1}"#).unwrap();
        devices.subscribe(&linked.id, Some(Subscription { other, ..push })).unwrap();
        let stored: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.file()).unwrap()).unwrap();
        assert_eq!((&stored["devices"][0]["push"]["quiet"], stored["devices"][0]["push"].get("junk")), (&true.into(), None));
    }

    #[test]
    fn a_damaged_key_is_made_again_and_a_damaged_byte_closes_the_list() {
        let dir = Dir::new("damaged");
        dir.devices().link("Chrome", HOME).unwrap();
        dir.devices().push_key().unwrap();
        let text = fs::read_to_string(dir.file()).unwrap();
        let mut stored: serde_json::Value = serde_json::from_str(&text).unwrap();
        stored["push_key"] = "x".into();
        fs::write(dir.file(), stored.to_string()).unwrap();
        let key = dir.devices().push_key().unwrap();
        assert_eq!(dir.devices().push_key().unwrap(), key);
        let broken: Vec<u8> = text.replace("Chrome", "Chr*me").bytes().map(|byte| if byte == b'*' { 0xff } else { byte }).collect();
        fs::write(dir.file(), broken).unwrap();
        assert!(dir.devices().access().is_err());
    }

    #[test]
    fn a_name_is_one_short_line_that_is_seen() {
        assert_eq!(clean_name("Chrome\n\t en  \u{202e}Android\u{200b}"), "Chrome en Android");
        assert_eq!(clean_name(" \u{200b}\u{7}\u{2800}"), "Dispositivo");
        assert_eq!(clean_name(&"ñ".repeat(500)).chars().count(), MAX_NAME);
    }
}
