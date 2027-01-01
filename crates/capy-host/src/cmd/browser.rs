//! Browser panels (D61): commands over [`capy_core::browser::Pool`]. Pages come out as raw JPEG
//! bytes when the panel asks for them, like terminal frames.

use std::sync::Arc;

use capy_core::browser::{self, Pool, Size, Viewer};
use serde::Serialize;

use crate::state::HostState;
use crate::Channel;

/// A browser panel shared by every client: in `capy-web`, ids belong to the client that owns them.
#[derive(Serialize)]
pub struct PanelBrowser {
    id: &'static str,
    name: &'static str,
    /// capy's own profiles, not the user's: browsers refuse to be driven on their default folder.
    profiles: Vec<String>,
}

/// `capy-web` gives each client its own pages; the desktop has a single window.
fn panel_of(st: &HostState, panel: &str) -> String {
    if st.screens.is_some() {
        format!("{}/{}", st.client, panel)
    } else {
        panel.to_owned()
    }
}

pub fn browser_list(st: &HostState) -> Result<Vec<PanelBrowser>, String> {
    let installed = browser::CATALOG.iter().filter(|c| browser::find_bin(c.bins).is_some());
    Ok(installed.map(|c| PanelBrowser { id: c.id, name: c.name, profiles: st.browsers.profiles(c.id) }).collect())
}

pub fn browser_open(st: &HostState, panel: String, browser: String, profile: String, url: String, viewer: String, size: Size, events: Channel) -> Result<(), String> {
    let web = st.screens.is_some();
    if web && !browser::is_panel_url(&url) {
        return Err("solo se abren direcciones https o http locales".into());
    }
    if web && Pool::is_agent_profile(&profile) {
        return Err("la página de un agente solo se abre en la app de escritorio".into());
    }
    let panel = panel_of(st, &panel);
    // In the window, [`browser_announce`] did it in the order of the user.
    if web {
        st.browsers.expect(&panel, &viewer);
    }
    let viewer = Viewer {
        id: viewer,
        size,
        sink: Arc::new(move |event| {
            let _ = events.send(event);
        }),
    };
    st.browsers.open(&panel, &browser, &profile, &url, viewer)
}

/// For the window, whose commands run each in a thread: called before, in the order the user acts,
/// so that a close does not overtake the open before it.
pub fn browser_announce(st: &HostState, command: &str, args: &serde_json::Value) {
    let text = |name: &str| args.get(name).and_then(|value| value.as_str());
    match (command, text("panel"), text("viewer")) {
        ("browser_open", Some(panel), Some(viewer)) => st.browsers.expect(panel, viewer),
        ("browser_close", Some(panel), _) => st.browsers.forget(panel),
        _ => {}
    }
}

pub fn browser_hide(st: &HostState, panel: String, viewer: String) -> Result<(), String> {
    let panel = panel_of(st, &panel);
    st.browsers.hide(&panel, Some(&viewer));
    Ok(())
}

/// The window (re)loaded: panels it no longer shows must not stay loaded forever.
pub fn browser_hide_all(st: &HostState) -> Result<(), String> {
    if st.screens.is_some() {
        st.browsers.hide_of(&format!("{}/", st.client));
    } else {
        st.browsers.hide_all();
    }
    Ok(())
}

pub fn browser_close(st: &HostState, panel: String) -> Result<(), String> {
    let panel = panel_of(st, &panel);
    if st.screens.is_some() {
        st.browsers.forget(&panel);
    }
    st.browsers.close(&panel);
    Ok(())
}

pub fn browser_resize(st: &HostState, panel: String, size: Size) -> Result<(), String> {
    let panel = panel_of(st, &panel);
    st.browsers.tab(&panel)?.resize(size)
}

/// In place, so keys and clicks keep their order; it only queues them.
pub fn browser_input(st: &HostState, panel: String, input: browser::Input) -> Result<(), String> {
    let panel = panel_of(st, &panel);
    st.browsers.tab(&panel)?.input(input)
}

pub fn browser_frame(st: &HostState, panel: String) -> Result<Vec<u8>, String> {
    let panel = panel_of(st, &panel);
    Ok(st.browsers.tab(&panel)?.take_frame())
}

pub fn browser_navigate(st: &HostState, panel: String, url: String) -> Result<(), String> {
    if !browser::is_panel_url(&url) {
        return Err("solo se abren direcciones https o http locales".into());
    }
    let panel = panel_of(st, &panel);
    st.browsers.tab(&panel)?.navigate(&url)
}

pub fn browser_reload(st: &HostState, panel: String) -> Result<(), String> {
    let panel = panel_of(st, &panel);
    st.browsers.tab(&panel)?.reload()
}

pub fn browser_go(st: &HostState, panel: String, step: i64) -> Result<(), String> {
    let panel = panel_of(st, &panel);
    st.browsers.tab(&panel)?.go(step.signum())
}

pub fn browser_copy(st: &HostState, panel: String) -> Result<String, String> {
    let panel = panel_of(st, &panel);
    st.browsers.tab(&panel)?.copy()
}

/// In a browser a page never gets a path of the machine: its empty answer is enough, and a panel
/// that is not open is not an error.
pub fn browser_files(st: &HostState, panel: String, request: u64, paths: Vec<String>) -> Result<(), String> {
    let panel = panel_of(st, &panel);
    let web = st.screens.is_some();
    let Ok(tab) = st.browsers.tab(&panel) else {
        return if web { Ok(()) } else { Err("el panel web no está abierto".into()) };
    };
    tab.choose_files(request, if web { &[] } else { &paths })
}

pub fn browser_dialog(st: &HostState, panel: String, accept: bool) -> Result<(), String> {
    let panel = panel_of(st, &panel);
    st.browsers.tab(&panel)?.answer_dialog(accept)
}
