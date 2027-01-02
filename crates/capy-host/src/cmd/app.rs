//! App-wide state the UI keeps on this machine (window state, config files) and the layout of
//! each Space on its host (D41).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use capy_core::notices::{self, Kind, Notice};
use capy_core::push::{self, Subscription};
use capy_core::screens::Screen;
use capy_core::web_devices::Device;
use capy_core::space_memory::{self, Chat, Cleared, Contents, Docs, Event, Lounge, Memory, Near, Open, Room, Shown, Space, TaskProgress, Texts, Version};
use capy_core::space_state::{SaveOutcome, StoredSpace};
use serde_json::Value;

use crate::state::HostState;

/// Each one may list a whole folder of documentation.
const MAX_FOLDERS: usize = 30;

/// Version, `home` and what the transport knows about its display; filled in by the transport.
pub fn app_info(st: &HostState) -> Result<Value, String> {
    Ok(st.info.clone())
}

pub fn state_load(st: &HostState, name: String) -> Result<Option<String>, String> {
    st.state.load(&name).map_err(|e| e.to_string())
}

pub fn state_save(st: &HostState, name: String, json: String) -> Result<(), String> {
    st.state.save(&name, &json).map_err(|e| e.to_string())
}

pub fn config_read(st: &HostState, name: String) -> Result<Option<String>, String> {
    st.config.read(&name)
}

pub fn config_dir_path(st: &HostState) -> Result<String, String> {
    Ok(st.config.dir().to_string_lossy().into_owned())
}

pub fn space_state_list(st: &HostState, host: Option<String>) -> Result<Vec<StoredSpace>, String> {
    st.workspaces.run(host, move |w| w.space_state_list())
}

pub fn space_state_load(st: &HostState, id: String, host: Option<String>) -> Result<Option<StoredSpace>, String> {
    st.workspaces.run(host, move |w| w.space_state_load(id))
}

pub fn space_state_save(st: &HostState, id: String, base_rev: u64, json: String, host: Option<String>) -> Result<SaveOutcome, String> {
    st.workspaces.run(host, move |w| w.space_state_save(id, base_rev, json))
}

pub fn space_state_delete(st: &HostState, id: String, host: Option<String>) -> Result<(), String> {
    st.workspaces.run(host, move |w| w.space_state_delete(id))
}

/// The page of a memory, and why it could not be brought up to date, if so.
#[derive(serde::Serialize)]
pub struct OpenedMemory {
    path: String,
    notice: Option<String>,
}

/// `README.md` of the memory the agents of a Space of this machine share (D70), created if missing.
pub fn space_memory_open(_st: &HostState, space: Space, texts: Texts) -> Result<OpenedMemory, String> {
    let folder = space_memory::root().join(&space.id);
    let said = |e: String| in_spanish(&e, &folder.to_string_lossy());
    let (path, old) = Memory::new(&space_memory::root(), space, texts).and_then(|memory| memory.open()).map_err(|e| format!("No se pudo abrir la memoria del espacio: {}", said(e)))?;
    let notice = old.map(|e| format!("La página de la memoria puede estar desactualizada: {}", said(e)));
    Ok(OpenedMemory { path: path.to_string_lossy().into_owned(), notice })
}

/// The file behind an event of the memory: its topic, its task or its decision.
pub fn space_memory_file(_st: &HostState, space: Space, texts: Texts, kind: String, what: String) -> Result<String, String> {
    let folder = space_memory::root().join(&space.id);
    let path = Memory::new(&space_memory::root(), space, texts)
        .and_then(|memory| memory.file_of(&kind, &what))
        .map_err(|e| in_spanish(&e, &folder.to_string_lossy()))?;
    Ok(path.to_string_lossy().into_owned())
}

fn read_memory<T>(space: Space, read: impl FnOnce(&Memory) -> Result<T, String>) -> Result<T, String> {
    let folder = space_memory::root().join(&space.id);
    Memory::new(&space_memory::root(), space, Texts::default()).and_then(|memory| read(&memory)).map_err(|e| in_spanish(&e, &folder.to_string_lossy()))
}

/// What the Memory panel lists.
pub fn space_memory_contents(_st: &HostState, space: Space) -> Result<Contents, String> {
    read_memory(space, |memory| memory.contents())
}

pub fn space_memory_show(_st: &HostState, space: Space, kind: String, name: String, archived: bool) -> Result<Shown, String> {
    read_memory(space, |memory| memory.shown(&kind, &name, archived))
}

pub fn space_memory_picture(_st: &HostState, space: Space, topic: String, name: String, archived: bool) -> Result<Vec<u8>, String> {
    read_memory(space, |memory| memory.picture(&topic, &name, archived))
}

/// Moves a topic to the documentation of its project (D86). Returns the new file.
pub fn space_memory_to_repo(_st: &HostState, space: Space, topic: String, folder: String) -> Result<String, String> {
    change_memory(space, |memory| memory.topic_to_repo(&topic, Path::new(&folder))).map(|path| path.to_string_lossy().into_owned())
}

/// A change of the user, which also writes the page of the memory again.
fn change_memory<T>(space: Space, change: impl FnOnce(&Memory) -> Result<T, String>) -> Result<T, String> {
    let root = space_memory::root();
    let folder = root.join(&space.id);
    Memory::new(&root, space, space_memory::last_texts(&root)).and_then(|memory| change(&memory)).map_err(|e| in_spanish(&e, &folder.to_string_lossy()))
}

/// Takes something out of what the agents read at the start, or brings it back (D87).
pub fn space_memory_archive(_st: &HostState, space: Space, kind: String, name: String, restore: bool) -> Result<(), String> {
    change_memory(space, |memory| memory.archive_by_user(&kind, &name, restore))
}

/// Only the user deletes (D87): no command of the agents leads here. `undo` brings it back.
pub fn space_memory_delete(_st: &HostState, space: Space, kind: String, name: String, archived: bool, undo: bool) -> Result<(), String> {
    change_memory(space, |memory| if undo { memory.undelete(&kind, &name, archived) } else { memory.delete(&kind, &name, archived) })
}

/// The versions of the instructions of the user, or of a topic.
pub fn space_memory_versions(_st: &HostState, space: Space, kind: String, name: String) -> Result<Vec<Version>, String> {
    change_memory(space, |memory| memory.versions(&kind, &name))
}

pub fn space_memory_version(_st: &HostState, space: Space, kind: String, name: String, commit: String) -> Result<String, String> {
    read_memory(space, |memory| memory.version(&kind, &name, &commit))
}

pub fn space_memory_go_back(_st: &HostState, space: Space, kind: String, name: String, commit: String) -> Result<(), String> {
    change_memory(space, |memory| memory.go_back(&kind, &name, &commit))
}

/// Where each project that these folders are in keeps its documentation (D86), once each.
pub fn project_docs(st: &HostState, folders: Vec<String>) -> Result<Vec<Docs>, String> {
    let mut all: Vec<Docs> = vec![];
    for folder in folders.iter().take(MAX_FOLDERS) {
        if let Some(docs) = space_memory::docs_of(Path::new(folder), &st.config) {
            if all.iter().all(|known| known.root != docs.root) {
                all.push(docs);
            }
        }
    }
    Ok(all)
}

/// The browsers that may open this machine with `capy-web` (D75), the last used first.
pub fn web_devices_list(st: &HostState) -> Result<Vec<Device>, String> {
    st.web_devices.list(st.web_device.as_deref())
}

/// Every `capy-web` watches the list, and closes what that browser has open.
pub fn web_device_revoke(st: &HostState, id: String) -> Result<(), String> {
    st.web_devices.revoke(&id)
}

/// Also the token and the codes of each `capy-web` that runs, which makes others.
pub fn web_devices_revoke_all(st: &HostState) -> Result<(), String> {
    st.web_devices.revoke_all()
}

/// How many days a linked browser can enter before it has to be linked again.
pub fn web_devices_days(st: &HostState) -> Result<u32, String> {
    st.web_devices.days()
}

pub fn web_devices_set_days(st: &HostState, days: u32) -> Result<(), String> {
    st.web_devices.set_days(days)
}

/// The browser that calls: only a linked one gets notices, because they end when it is revoked.
fn this_device(st: &HostState) -> Result<&str, String> {
    st.web_device.as_deref().ok_or_else(|| "solo un navegador vinculado puede recibir avisos".into())
}

/// The key that a browser needs to subscribe (D76).
pub fn web_push_key(st: &HostState) -> Result<String, String> {
    this_device(st)?;
    st.web_devices.push_key()
}

/// Where the notices of the browser that calls go. None: it wants no more.
pub fn web_push_subscribe(st: &HostState, subscription: Option<Subscription>) -> Result<(), String> {
    st.web_devices.subscribe(this_device(st)?, subscription)
}

const TEST_EVERY: Duration = Duration::from_secs(3);

/// A notice only for the browser that calls, which is not kept.
pub fn web_push_test(st: &HostState, title: String) -> Result<(), String> {
    let notice = Notice { id: "test".into(), at: 0, kind: Kind::Message, title: notices::clean(&title, 100, false), text: String::new(), tab: String::new() };
    let device = this_device(st)?;
    // Each one holds a worker of capy-web while the service answers.
    static LAST: Mutex<BTreeMap<String, Instant>> = Mutex::new(BTreeMap::new());
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    last.retain(|_, at| at.elapsed() < TEST_EVERY);
    if last.contains_key(device) {
        return Err("espera unos segundos antes de probar otra vez".into());
    }
    last.insert(device.into(), Instant::now());
    drop(last);
    if push::send_to(&st.web_devices, device, &notice)? { Ok(()) } else { Err("este navegador ya no está suscrito: activa los avisos otra vez".into()) }
}

/// The size and visibility of the screen of the browser that calls; the desktop has none.
pub fn screen_tell(st: &HostState, mut screen: Screen) -> Result<(), String> {
    let screens = st.screens.as_ref().ok_or("solo un navegador puede decir el tamaño de su pantalla")?;
    let device = st
        .web_device
        .as_deref()
        .and_then(|id| st.web_devices.list(Some(id)).ok())
        .and_then(|devices| devices.into_iter().find(|device| device.is_this).map(|device| device.name))
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "browser".into());
    screen.device = device;
    screens.set(&st.client, screen)
}

/// The last notices, the newest first. `signal` changes with each new one: `file_watch` tells when.
#[derive(serde::Serialize)]
pub struct NoticeList {
    signal: String,
    notices: Vec<Notice>,
}

pub fn notices_list(st: &HostState) -> Result<NoticeList, String> {
    Ok(NoticeList { signal: st.notices.signal()?.to_string_lossy().into_owned(), notices: st.notices.list()? })
}

pub fn notices_clear(st: &HostState) -> Result<(), String> {
    st.notices.clear()
}

/// The file a board asks to open, with the same checks as `capy ui open`.
pub fn board_file(_: &HostState, path: String, line: Option<u32>, end: Option<u32>, folder: String) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let open = capy_core::control::find("open").ok_or("no existe el comando open")?;
    let args = serde_json::json!({ "path": path, "line": line, "end": end });
    capy_core::control::validate(open, args.as_object().cloned().unwrap_or_default(), std::path::Path::new(&folder))
}

/// The last things that the agents of a Space did or told each other (D71). One of `signals` changes
/// with each new one: `file_watch` tells when.
#[derive(serde::Serialize)]
pub struct SpaceEvents {
    signals: [String; 2],
    events: Vec<WindowEvent>,
}

#[derive(serde::Serialize)]
struct WindowEvent {
    #[serde(flatten)]
    event: Event,
    terminal: Option<u64>,
}

pub fn space_events(_st: &HostState, space: Space) -> Result<SpaceEvents, String> {
    let folder = space_memory::root().join(&space.id);
    let (events, signals) = Memory::new(&space_memory::root(), space, Texts::default()).and_then(|memory| memory.events()).map_err(|e| in_spanish(&e, &folder.to_string_lossy()))?;
    Ok(SpaceEvents { signals, events: events.into_iter().map(|event| WindowEvent { terminal: event.terminal(), event }).collect() })
}

/// How far the tasks in progress of every Space are. `signal` changes with each news: `file_watch`
/// tells when.
#[derive(serde::Serialize)]
pub struct TasksProgress {
    signal: String,
    tasks: Vec<TaskProgress>,
}

pub fn tasks_progress(st: &HostState) -> Result<TasksProgress, String> {
    let (signal, tasks) = space_memory::progress_of_tasks(&space_memory::root(), || super::open_terminals(st)).map_err(|e| chat_error(&e))?;
    Ok(TasksProgress { signal: signal.to_string_lossy().into_owned(), tasks })
}

/// The bus of the agents as a chat, for the user to read and to write in it (D71).
pub fn chat_read(st: &HostState) -> Result<Chat, String> {
    lounge().chat(&super::open_terminals(st)?).map_err(|e| chat_error(&e))
}

/// `names`: the agents of the window. The files are only paths of this machine.
pub fn chat_say(st: &HostState, room: Room, text: String, files: Vec<String>, names: Vec<Near>) -> Result<(), String> {
    if let Some(missing) = files.iter().find(|file| !std::path::Path::new(file).is_absolute() || !std::path::Path::new(file).exists()) {
        return Err(format!("no existe {missing}: escribe la ruta completa de un archivo de esta máquina"));
    }
    lounge().say(room, &text, &files, &names, &super::open_terminals(st)?).map_err(|e| chat_error(&e))
}

pub fn chat_see(_st: &HostState, conversation: String, number: u64) -> Result<(), String> {
    lounge().see(&conversation, number).map_err(|e| chat_error(&e))
}

/// The user clears conversations of the chat, and deletes topics.
pub fn chat_clear(_st: &HostState, rooms: Vec<Cleared>) -> Result<(), String> {
    lounge().clear(&rooms).map_err(|e| chat_error(&e))
}

pub fn chat_lead(st: &HostState, space: String, who: Option<Open>) -> Result<(), String> {
    if !capy_core::space_state::valid_id(&space) {
        return Err("el espacio no es válido".into());
    }
    lounge().lead(&space, who, &super::open_terminals(st)?).map_err(|e| chat_error(&e))
}

fn lounge() -> Lounge {
    Lounge::new(&space_memory::root())
}

fn chat_error(e: &str) -> String {
    match e {
        space_memory::GONE => "ese agente ya no está abierto".into(),
        _ => format!("no se pudo usar el chat: {e}"),
    }
}

/// What an agent is told in English, for the user.
fn in_spanish(e: &str, folder: &str) -> String {
    if e.contains(space_memory::NOT_THERE) {
        return "Ya no está en la memoria".into();
    }
    let known = [
        (space_memory::TAKEN, "ya hay otro con ese nombre en la memoria o en el archivo"),
        ("there is already another", "ya hay otro con ese nombre en la memoria o en el archivo"),
        ("there is no ", "ya no está en la memoria"),
        ("is not archived", "ya no está archivado"),
        ("archive some", "la memoria ya tiene el máximo de cosas de este tipo; archiva o elimina alguna"),
        ("the user can delete some", "el archivo está lleno; elimina algo"),
        (space_memory::NO_GIT, "git no está instalado, y la memoria del espacio lo necesita"),
        (space_memory::BUSY, "hay una operación de git a medias; termínala o cancélala (por ejemplo, con git revert --abort), y hasta entonces los agentes no pueden guardar nada"),
        (space_memory::OLD_COMMIT, "hay un commit antiguo abierto, y hay que volver a una rama"),
        (space_memory::LOCKED, "la memoria está en uso; prueba otra vez en unos segundos"),
        (space_memory::SLOW, "git tardó demasiado"),
        (space_memory::FOREIGN, "la configuración de git de la memoria tiene ajustes que podrían ejecutar programas; quítalos de .git/config, y borra .git/commondir si existe"),
        (space_memory::NESTED, "hay otro repositorio de git dentro de la memoria del espacio; sácalo de ahí"),
        (space_memory::CHANGING, "un archivo de la memoria cambia sin parar; prueba otra vez en unos segundos"),
        (space_memory::TOO_LARGE, "el historial de la memoria es demasiado grande, y hay que reducirlo"),
        ("cannot be read and was left as it is", "el archivo de este tema está dañado; corrígelo o bórralo"),
        ("is not valid and was left as it is", "este archivo está dañado; corrígelo o bórralo"),
        ("is too large", "este archivo es demasiado grande para mostrarlo"),
        ("only the user can change it", "este tema es demasiado grande para eso"),
        ("has more than", "este tema es demasiado grande para eso"),
        ("could not be made a note", "este tema no se pudo convertir en una nota"),
        ("it is not a note", "el archivo de este tema está dañado; corrígelo o bórralo"),
        (space_memory::NOT_PLAIN, "hay un enlace u otra cosa donde debería haber un archivo o una carpeta normal"),
    ];
    match known.iter().find(|(english, _)| e.contains(english)) {
        Some((space_memory::NO_GIT, spanish)) => spanish.to_string(),
        // The one to take out, not the memory.
        Some((space_memory::NESTED, spanish)) => format!("{spanish} (carpeta {})", e.split_once(": ").map_or(folder, |(_, nested)| nested)),
        Some((_, spanish)) => format!("{spanish} (carpeta {folder})"),
        None => {
            let starts = [("git failed in ", "git falló en "), ("could not write ", "no se pudo escribir "), ("could not create ", "no se pudo crear "), ("could not read ", "no se pudo leer "), ("could not lock the memory of the Space", "no se pudo reservar la memoria")];
            starts.iter().find_map(|(english, spanish)| Some(format!("{spanish}{}", e.strip_prefix(english)?))).unwrap_or_else(|| e.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_reads_in_spanish_why_and_where() {
        let busy = in_spanish(&format!("{}: /m/w1", space_memory::BUSY), "/m/w1");
        assert!(busy.starts_with("hay una operación de git a medias") && busy.ends_with("(carpeta /m/w1)"));
        assert_eq!(in_spanish("git failed in /m/w1: x", "/m/w1"), "git falló en /m/w1: x");
        assert!(in_spanish(&format!("/m/w1/.git is {}", space_memory::NOT_PLAIN), "/m/w1").starts_with("hay un enlace"));
        for english in [space_memory::OLD_COMMIT, space_memory::LOCKED, space_memory::SLOW, space_memory::FOREIGN, space_memory::CHANGING, space_memory::TOO_LARGE] {
            let spanish = in_spanish(&format!("{english}: x"), "/m/w1");
            assert!(!spanish.contains(english) && spanish.ends_with("(carpeta /m/w1)"), "{spanish}");
        }
        assert!(in_spanish(&format!("{}: /m/w1/a", space_memory::NESTED), "/m/w1").ends_with("sácalo de ahí (carpeta /m/w1/a)"));
        assert_eq!(in_spanish("could not write /m/w1/.git/capy-write.json: x", "/m/w1"), "no se pudo escribir /m/w1/.git/capy-write.json: x");
        for english in ["/m/w1/memory/a.carpi cannot be read and was left as it is; the user has to correct it: x", "/m/w1/tasks/T1.json is not valid and was left as it is; the user has to correct it: x", "/m/w1/tasks/T1.json is too large", "it is not a note: x"] {
            assert!(in_spanish(english, "/m/w1").contains(" archivo "), "{english}");
        }
        assert_eq!(in_spanish(space_memory::NO_GIT, "/m/w1"), "git no está instalado, y la memoria del espacio lo necesita");
    }
}
