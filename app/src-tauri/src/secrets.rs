//! A small client of the freedesktop Secret Service (GNOME Keyring, KWallet) over the session
//! bus, for the little capy keeps encrypted at rest: the Cloudflare tunnel config (D47). Items
//! live in the default collection, found by the attributes `application=capy` + `key=<key>`.
//! The "plain" session is used: the secret only crosses this user's own session bus.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use dbus::arg::{PropMap, RefArg, Variant};
use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
use dbus::blocking::{Connection, Proxy};
use dbus::message::MatchRule;
use dbus::Path;

const DEST: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE: &str = "org.freedesktop.Secret.Service";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// How long an unlock prompt (the keyring's password dialog) may take.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

type Secret = (Path<'static>, Vec<u8>, Vec<u8>, String);

fn err(e: impl std::fmt::Display) -> String {
    format!("llavero del sistema: {e}")
}

fn attributes(key: &str) -> HashMap<String, String> {
    HashMap::from([("application".to_string(), "capy".to_string()), ("key".to_string(), key.to_string())])
}

struct Session<'c> {
    conn: &'c Connection,
    path: Path<'static>,
}

impl<'c> Session<'c> {
    fn open(conn: &'c Connection) -> Result<Self, String> {
        let (_, path): (Variant<Box<dyn RefArg>>, Path<'static>) =
            service(conn).method_call(SERVICE, "OpenSession", ("plain", Variant(Box::new(String::new()) as Box<dyn RefArg>))).map_err(|e| err(format!("no hay un llavero disponible ({e})")))?;
        Ok(Self { conn, path })
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let _: Result<(), _> = self.conn.with_proxy(DEST, self.path.clone(), CALL_TIMEOUT).method_call("org.freedesktop.Secret.Session", "Close", ());
    }
}

fn service(conn: &Connection) -> Proxy<'_, &Connection> {
    conn.with_proxy(DEST, SERVICE_PATH, CALL_TIMEOUT)
}

/// Runs the unlock prompt at `prompt` (if any) and waits for the user to answer it.
fn run_prompt(conn: &Connection, prompt: Path<'static>) -> Result<(), String> {
    if &*prompt == "/" {
        return Ok(());
    }
    let done = std::sync::Arc::new(std::sync::Mutex::new(None::<bool>));
    let seen = done.clone();
    let rule = MatchRule::new_signal("org.freedesktop.Secret.Prompt", "Completed").with_path(prompt.clone());
    let token = conn
        .add_match(rule, move |(dismissed, _): (bool, Variant<Box<dyn RefArg>>), _, _| {
            *seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(dismissed);
            false
        })
        .map_err(err)?;
    let _: () = conn.with_proxy(DEST, prompt, CALL_TIMEOUT).method_call("org.freedesktop.Secret.Prompt", "Prompt", ("",)).map_err(err)?;
    let deadline = Instant::now() + PROMPT_TIMEOUT;
    let outcome = loop {
        if let Some(dismissed) = *done.lock().unwrap_or_else(|e| e.into_inner()) {
            break Some(dismissed);
        }
        if Instant::now() > deadline {
            break None;
        }
        conn.process(Duration::from_millis(200)).map_err(err)?;
    };
    let _ = conn.remove_match(token);
    match outcome {
        Some(false) => Ok(()),
        Some(true) => Err(err("se canceló el desbloqueo")),
        None => Err(err("el desbloqueo no respondió a tiempo")),
    }
}

fn unlock(conn: &Connection, objects: Vec<Path<'static>>) -> Result<(), String> {
    if objects.is_empty() {
        return Ok(());
    }
    let (_, prompt): (Vec<Path<'static>>, Path<'static>) = service(conn).method_call(SERVICE, "Unlock", (objects,)).map_err(err)?;
    run_prompt(conn, prompt)
}

/// The secret stored under `key`, if there is one.
pub fn get(key: &str) -> Result<Option<String>, String> {
    let conn = Connection::new_session().map_err(err)?;
    let (unlocked, locked): (Vec<Path<'static>>, Vec<Path<'static>>) = service(&conn).method_call(SERVICE, "SearchItems", (attributes(key),)).map_err(err)?;
    let Some(item) = unlocked.first().or(locked.first()).cloned() else { return Ok(None) };
    if unlocked.is_empty() {
        unlock(&conn, vec![item.clone()])?;
    }
    let session = Session::open(&conn)?;
    let (secrets,): (HashMap<Path<'static>, Secret>,) = service(&conn).method_call(SERVICE, "GetSecrets", (vec![item.clone()], session.path.clone())).map_err(err)?;
    let Some((_, _, value, _)) = secrets.get(&item) else { return Ok(None) };
    String::from_utf8(value.clone()).map(Some).map_err(err)
}

/// Stores `value` under `key` in the default collection, replacing what was there.
pub fn set(key: &str, label: &str, value: &str) -> Result<(), String> {
    let conn = Connection::new_session().map_err(err)?;
    let (collection,): (Path<'static>,) = service(&conn).method_call(SERVICE, "ReadAlias", ("default",)).map_err(err)?;
    if &*collection == "/" {
        return Err(err("no hay una colección predeterminada"));
    }
    let locked: bool = conn.with_proxy(DEST, collection.clone(), CALL_TIMEOUT).get(COLLECTION, "Locked").map_err(err)?;
    if locked {
        unlock(&conn, vec![collection.clone()])?;
    }
    let session = Session::open(&conn)?;
    let mut props: PropMap = HashMap::new();
    props.insert("org.freedesktop.Secret.Item.Label".into(), Variant(Box::new(label.to_string())));
    props.insert("org.freedesktop.Secret.Item.Attributes".into(), Variant(Box::new(attributes(key))));
    let secret: Secret = (session.path.clone(), Vec::new(), value.as_bytes().to_vec(), "text/plain; charset=utf8".into());
    let (_, prompt): (Path<'static>, Path<'static>) =
        conn.with_proxy(DEST, collection, CALL_TIMEOUT).method_call(COLLECTION, "CreateItem", (props, secret, true)).map_err(err)?;
    run_prompt(&conn, prompt)
}
