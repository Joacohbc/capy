//! One page of the headless browser shown in a panel: what it reports and what the panel sends.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};

use super::cdp::{lock, Client, Event};

/// Where a page's events go (`{ kind, … }`), usually the panel's channel.
pub type Sink = Arc<dyn Fn(Value) + Send + Sync>;

const MAX_SIDE: u32 = 4096;
const JPEG_QUALITY: u32 = 90;
const MAX_COPY_CHARS: usize = 1_000_000;
const MAX_FILES: usize = 20;
/// What the panel shows of a title, or of an address it cannot save.
const MAX_SHOWN_CHARS: usize = 2048;
const MAX_DIALOG_CHARS: usize = 10_000;
/// A page the browser opens this soon after a click is the answer to that click.
/// Console lines kept for the agent that uses the page.
const MAX_LOGS: usize = 200;
const CLICK_WINDOW: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
    /// Physical pixels per CSS pixel.
    pub scale: f64,
}

impl Size {
    fn clamped(self) -> Size {
        let scale = if self.scale.is_finite() { self.scale.clamp(0.5, 3.0) } else { 1.0 };
        Size { width: self.width.clamp(1, MAX_SIDE), height: self.height.clamp(1, MAX_SIDE), scale }
    }

    fn metrics(self) -> Value {
        json!({ "width": self.width, "height": self.height, "deviceScaleFactor": self.scale, "mobile": false })
    }

    fn screencast(self) -> Value {
        let px = |side: u32| (f64::from(side) * self.scale).ceil() as u32;
        json!({ "format": "jpeg", "quality": JPEG_QUALITY, "maxWidth": px(self.width), "maxHeight": px(self.height) })
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MouseAction {
    Pressed,
    Released,
    Moved,
}

/// What the panel may send to the page. Coordinates are CSS pixels of the page.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Input {
    Mouse { action: MouseAction, x: f64, y: f64, button: String, buttons: u32, clicks: u32, modifiers: u32 },
    Wheel { x: f64, y: f64, dx: f64, dy: f64, modifiers: u32 },
    Key { down: bool, key: String, code: String, key_code: u32, text: Option<String>, modifiers: u32, repeat: bool },
    Text { text: String },
}

impl Input {
    fn command(self) -> (&'static str, Value) {
        match self {
            Input::Mouse { action, x, y, button, buttons, clicks, modifiers } => {
                let kind = match action {
                    MouseAction::Pressed => "mousePressed",
                    MouseAction::Released => "mouseReleased",
                    MouseAction::Moved => "mouseMoved",
                };
                ("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": clicks, "modifiers": modifiers }))
            }
            Input::Wheel { x, y, dx, dy, modifiers } => ("Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy, "modifiers": modifiers })),
            Input::Key { down, key, code, key_code, text, modifiers, repeat } => {
                let kind = match (down, &text) {
                    (true, Some(_)) => "keyDown",
                    (true, None) => "rawKeyDown",
                    (false, _) => "keyUp",
                };
                let mut params = json!({ "type": kind, "key": key, "code": code, "windowsVirtualKeyCode": key_code, "nativeVirtualKeyCode": key_code, "modifiers": modifiers, "autoRepeat": repeat });
                if let (true, Some(text)) = (down, text) {
                    params["text"] = text.into();
                }
                ("Input.dispatchKeyEvent", params)
            }
            Input::Text { text } => ("Input.insertText", json!({ "text": text })),
        }
    }
}

/// The panel component that shows a page.
#[derive(Clone)]
pub struct Viewer {
    /// New each time the panel opens the page: hiding with an old one does nothing.
    pub id: String,
    pub size: Size,
    pub sink: Sink,
}

struct State {
    viewer: Viewer,
    /// The last picture, and the numbers that acknowledge it and the ones it replaced. The browser
    /// stops after a few without an answer, so a panel that does not keep up never piles them up.
    frame: Option<(Vec<u8>, Vec<i64>)>,
    /// The `<input type=file>` waiting for files: request number, field and whether it takes many.
    chooser: Option<(u64, i64, bool)>,
    choosers: u64,
    /// The `alert` or `confirm` that holds the page.
    dialog: Option<Value>,
    /// The file chooser opened with nobody looking; told to the panel when it is back.
    unseen: Option<Value>,
    hidden_since: Option<Instant>,
    clicked: Option<Instant>,
    /// A history request is on its way, and whether something changed since.
    history: (bool, bool),
    /// Whether the page is loading, its address, and whether that address failed.
    loading: bool,
    place: (String, bool),
    logs: VecDeque<String>,
}

pub struct Tab {
    pub target: String,
    pub session: String,
    client: Arc<Client>,
    /// An agent uses this page: it can act on it and read its console.
    for_agent: bool,
    state: Mutex<State>,
}

impl Tab {
    /// Attaches to a new blank page. The caller routes the events of `session` before
    /// [`Tab::begin`], or the first ones would be lost.
    pub fn create(client: Arc<Client>, mut viewer: Viewer, for_agent: bool) -> Result<Tab, String> {
        let size = viewer.size.clamped();
        viewer.size = size;
        // Its own window: only the front page of a window is painted.
        let created = client.call("", "Target.createTarget", json!({ "url": "about:blank", "newWindow": true, "width": size.width, "height": size.height }))?;
        let target = created["targetId"].as_str().unwrap_or_default().to_owned();
        let attached = client.call("", "Target.attachToTarget", json!({ "targetId": target, "flatten": true }))?;
        let session = attached["sessionId"].as_str().ok_or("el navegador no abrió la página")?.to_owned();
        let state = Mutex::new(State { viewer, frame: None, chooser: None, choosers: 0, dialog: None, unseen: None, hidden_since: None, clicked: None, history: (false, false), loading: false, place: Default::default(), logs: VecDeque::new() });
        Ok(Tab { target, session, client, for_agent, state })
    }

    pub fn begin(&self, url: &str) -> Result<(), String> {
        self.call("Page.enable", json!({}))?;
        if self.for_agent {
            self.call("Runtime.enable", json!({}))?;
            self.call("Log.enable", json!({}))?;
        }
        self.call("Page.setInterceptFileChooserDialog", json!({ "enabled": true }))?;
        self.call("Emulation.setFocusEmulationEnabled", json!({ "enabled": true }))?;
        // Every address the page goes to passes the rule of `is_panel_url`; the rest is https.
        self.call("Fetch.enable", json!({ "patterns": [{ "urlPattern": "http://*", "resourceType": "Document" }] }))?;
        let size = lock(&self.state).viewer.size;
        self.call("Emulation.setDeviceMetricsOverride", size.metrics())?;
        self.call("Page.startScreencast", size.screencast())?;
        self.navigate(url)
    }

    pub(super) fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        self.client.call(&self.session, method, params)
    }

    fn send(&self, method: &str, params: Value) -> Result<(), String> {
        self.client.send(&self.session, method, params)
    }

    pub fn emit(&self, event: Value) {
        let sink = lock(&self.state).viewer.sink.clone();
        sink(event);
    }

    /// Something the page needs an answer to: kept for later if the panel is hidden.
    fn ask(&self, event: Value) {
        {
            let mut st = lock(&self.state);
            if st.hidden_since.is_some() {
                st.unseen = Some(event);
                return;
            }
        }
        self.emit(event);
    }

    /// The panel is back (another tab of capy was in front): stream to its new channel.
    pub fn show(self: &Arc<Self>, mut viewer: Viewer) -> Result<(), String> {
        let size = viewer.size.clamped();
        viewer.size = size;
        let waiting = {
            let mut st = lock(&self.state);
            (st.viewer, st.hidden_since, st.frame) = (viewer, None, None);
            [st.unseen.take(), st.dialog.clone()]
        };
        for event in waiting.into_iter().flatten() {
            self.emit(event);
        }
        self.restart(size)?;
        self.report_history();
        Ok(())
    }

    /// Out of sight. `viewer` is the one that leaves: nothing happens if another already took over.
    pub fn hide(&self, viewer: Option<&str>) -> Result<(), String> {
        {
            let mut st = lock(&self.state);
            if viewer.is_some_and(|id| id != st.viewer.id) {
                return Ok(());
            }
            st.hidden_since.get_or_insert_with(Instant::now);
            st.frame = None;
        }
        self.send("Page.stopScreencast", json!({}))
    }

    pub fn hidden_since(&self) -> Option<Instant> {
        lock(&self.state).hidden_since
    }

    pub fn resize(&self, size: Size) -> Result<(), String> {
        let size = size.clamped();
        {
            let mut st = lock(&self.state);
            if st.viewer.size == size || st.hidden_since.is_some() {
                return Ok(());
            }
            st.viewer.size = size;
        }
        self.restart(size)
    }

    fn restart(&self, size: Size) -> Result<(), String> {
        self.send("Page.stopScreencast", json!({}))?;
        self.send("Emulation.setDeviceMetricsOverride", size.metrics())?;
        self.send("Page.startScreencast", size.screencast())
    }

    /// The last picture (JPEG), empty if there is none new; asks the browser for the next one.
    pub fn take_frame(&self) -> Vec<u8> {
        let Some((image, numbers)) = lock(&self.state).frame.take() else { return Vec::new() };
        for number in numbers {
            let _ = self.send("Page.screencastFrameAck", json!({ "sessionId": number }));
        }
        image
    }

    pub fn input(&self, input: Input) -> Result<(), String> {
        if matches!(input, Input::Mouse { action: MouseAction::Released, .. } | Input::Key { down: true, .. }) {
            lock(&self.state).clicked = Some(Instant::now());
        }
        let (method, params) = input.command();
        self.send(method, params)
    }

    /// Goes to an address already checked by the caller. It does not wait: a slow server must
    /// not hold the panel.
    pub fn navigate(&self, url: &str) -> Result<(), String> {
        lock(&self.state).loading = true;
        self.send("Page.navigate", json!({ "url": url }))
    }

    /// An address the page wanted in a new window. The page of an agent goes there itself: it has
    /// one panel, and a new one would be out of its reach.
    pub(super) fn popup(&self, url: &str) {
        if self.for_agent {
            let _ = self.navigate(url);
        } else {
            self.emit(json!({ "kind": "popup", "url": url }));
        }
    }

    /// Out of sight but in use: it is not unloaded yet.
    pub(super) fn touch(&self) {
        if let Some(since) = &mut lock(&self.state).hidden_since {
            *since = Instant::now();
        }
    }

    pub(super) fn is_loading(&self) -> bool {
        lock(&self.state).loading
    }

    pub(super) fn place(&self) -> (String, bool) {
        lock(&self.state).place.clone()
    }

    pub(super) fn dialog_text(&self) -> Option<String> {
        lock(&self.state).dialog.as_ref().map(|dialog| dialog["message"].as_str().unwrap_or_default().to_owned())
    }

    pub(super) fn take_logs(&self) -> Vec<String> {
        lock(&self.state).logs.drain(..).collect()
    }

    pub fn reload(&self) -> Result<(), String> {
        self.send("Page.reload", json!({}))
    }

    /// Moves `step` entries in the history of the page; nothing past its ends.
    pub fn go(&self, step: i64) -> Result<(), String> {
        let history = self.call("Page.getNavigationHistory", json!({}))?;
        let index = history["currentIndex"].as_i64().unwrap_or(0) + step;
        let entry = usize::try_from(index).ok().and_then(|i| history["entries"].get(i));
        match entry.and_then(|e| e["id"].as_i64()) {
            Some(id) => self.send("Page.navigateToHistoryEntry", json!({ "entryId": id })),
            None => Ok(()),
        }
    }

    /// The selected text, for the system clipboard: the headless browser has its own.
    pub fn copy(&self) -> Result<String, String> {
        const SELECTION: &str = "(() => { let d = document, a = d.activeElement; while (a?.contentDocument || a?.shadowRoot) { d = a.contentDocument ?? a.shadowRoot; a = d.activeElement; } \
            if (a?.type === 'password') return ''; \
            if (typeof a?.selectionStart === 'number' && a.selectionEnd > a.selectionStart) return a.value.slice(a.selectionStart, a.selectionEnd); \
            return String((d.getSelection?.() ?? getSelection()) ?? ''); })()";
        let result = self.call("Runtime.evaluate", json!({ "expression": SELECTION, "returnByValue": true }))?;
        Ok(result["result"]["value"].as_str().unwrap_or_default().chars().take(MAX_COPY_CHARS).collect())
    }

    /// Gives the files the user picked to the field of the page that asked in `request`; none
    /// cancels it. Nothing happens if the page asked again or left meanwhile.
    pub fn choose_files(&self, request: u64, paths: &[String]) -> Result<(), String> {
        let Some((_, node, multiple)) = lock(&self.state).chooser.take_if(|(asked, ..)| *asked == request) else { return Ok(()) };
        if paths.is_empty() {
            return Ok(());
        }
        if paths.len() > if multiple { MAX_FILES } else { 1 } {
            return Err("demasiados archivos".into());
        }
        if let Some(bad) = paths.iter().find(|p| !std::path::Path::new(p).is_absolute() || !std::path::Path::new(p).is_file()) {
            return Err(format!("no es un archivo: {bad}"));
        }
        self.call("DOM.setFileInputFiles", json!({ "files": paths, "backendNodeId": node })).map(|_| ())
    }

    pub fn answer_dialog(&self, accept: bool) -> Result<(), String> {
        lock(&self.state).dialog = None;
        self.send("Page.handleJavaScriptDialog", json!({ "accept": accept }))
    }

    pub fn close(&self) {
        let _ = self.client.send("", "Target.closeTarget", json!({ "targetId": self.target }));
    }

    /// When the user last clicked or typed, if a page opened now may be its answer; used once.
    pub(super) fn take_click(&self) -> Option<Instant> {
        let mut st = lock(&self.state);
        st.clicked.take_if(|at| at.elapsed() < CLICK_WINDOW)
    }

    /// Tells the panel where the page is. One request at a time: a page can change its address
    /// thousands of times per second.
    fn report_history(self: &Arc<Self>) {
        {
            let mut st = lock(&self.state);
            let waiting = st.history.0;
            st.history = (true, waiting);
            if waiting {
                return;
            }
        }
        let me = Arc::downgrade(self);
        let asked = self.client.send_then(&self.session, "Page.getNavigationHistory", json!({}), move |result| {
            let Some(me) = me.upgrade() else { return };
            let again = std::mem::take(&mut lock(&me.state).history).1;
            if let Some(page) = result.ok().as_ref().and_then(page_event) {
                me.emit(page);
            }
            if again {
                me.report_history();
            }
        });
        if asked.is_err() {
            lock(&self.state).history = (false, false);
        }
    }

    /// Handles an event of this page. Runs on the reader thread: it never waits for a reply.
    pub(super) fn on_event(self: &Arc<Self>, event: Event) {
        let p = event.params;
        let main_frame = || p["frameId"] == self.target.as_str();
        match event.method.as_str() {
            "Page.screencastFrame" => {
                let Some(number) = p["sessionId"].as_i64() else { return };
                let Ok(image) = base64::engine::general_purpose::STANDARD.decode(p["data"].as_str().unwrap_or_default()) else { return };
                {
                    let mut st = lock(&self.state);
                    if st.hidden_since.is_some() {
                        return;
                    }
                    let mut numbers = st.frame.take().map(|(_, numbers)| numbers).unwrap_or_default();
                    numbers.push(number);
                    st.frame = Some((image, numbers));
                }
                self.emit(json!({ "kind": "frame" }));
            }
            // The address goes ahead of the history, which a page can make too long to read.
            "Page.frameNavigated" if p["frame"]["parentId"].is_null() => {
                {
                    let mut st = lock(&self.state);
                    (st.chooser, st.unseen) = (None, None);
                    let failed = p["frame"]["unreachableUrl"].as_str();
                    st.place = (without_user(failed.or(p["frame"]["url"].as_str()).unwrap_or_default()).into_owned(), failed.is_some());
                }
                if p["frame"]["unreachableUrl"].is_null() {
                    self.emit(address_event(&p["frame"]["url"]));
                }
                self.report_history();
            }
            "Page.navigatedWithinDocument" if main_frame() => {
                {
                    let mut st = lock(&self.state);
                    st.loading = false;
                    st.place = (without_user(p["url"].as_str().unwrap_or_default()).into_owned(), false);
                }
                self.emit(address_event(&p["url"]));
                self.report_history();
            }
            // Only plain `http` documents pause. A frame keeps its address; the page itself goes
            // to `https` unless it is on this machine.
            "Fetch.requestPaused" => {
                let (id, url) = (&p["requestId"], p["request"]["url"].as_str().unwrap_or_default());
                let _ = match url.strip_prefix("http://") {
                    Some(rest) if main_frame() && !super::is_panel_url(url) => {
                        let location = json!([{ "name": "Location", "value": format!("https://{rest}") }]);
                        self.send("Fetch.fulfillRequest", json!({ "requestId": id, "responseCode": 307, "responseHeaders": location }))
                    }
                    _ => self.send("Fetch.continueRequest", json!({ "requestId": id })),
                };
            }
            "Page.frameStartedLoading" if main_frame() => {
                lock(&self.state).loading = true;
                self.emit(json!({ "kind": "loading", "on": true }));
            }
            "Page.frameStoppedLoading" if main_frame() => {
                lock(&self.state).loading = false;
                self.emit(json!({ "kind": "loading", "on": false }));
                self.report_history();
            }
            "Page.windowOpen" if p["userGesture"] == true && super::is_panel_url(p["url"].as_str().unwrap_or_default()) => {
                lock(&self.state).clicked = None;
                self.popup(p["url"].as_str().unwrap_or_default());
            }
            "Page.fileChooserOpened" => {
                let Some(node) = p["backendNodeId"].as_i64() else { return };
                let multiple = p["mode"] == "selectMultiple";
                let request = {
                    let mut st = lock(&self.state);
                    st.choosers += 1;
                    st.chooser = Some((st.choosers, node, multiple));
                    st.choosers
                };
                self.ask(json!({ "kind": "files", "request": request, "multiple": multiple }));
            }
            // The page is frozen until a dialog is answered.
            "Page.javascriptDialogOpening" => match p["type"].as_str() {
                Some(kind @ ("alert" | "confirm")) => {
                    let dialog = json!({ "kind": "dialog", "type": kind, "message": cut(p["message"].as_str().unwrap_or_default(), MAX_DIALOG_CHARS), "from": cut(host_of(p["url"].as_str().unwrap_or_default()), 300) });
                    lock(&self.state).dialog = Some(dialog.clone());
                    self.emit(dialog);
                }
                kind => drop(self.answer_dialog(kind == Some("beforeunload"))),
            },
            "Page.javascriptDialogClosed" => {
                lock(&self.state).dialog = None;
                self.emit(json!({ "kind": "dialog", "type": null }));
            }
            method if self.for_agent => {
                let Some(line) = super::agent::log_line(method, &p) else { return };
                let mut st = lock(&self.state);
                if st.logs.len() == MAX_LOGS {
                    st.logs.pop_front();
                }
                st.logs.push_back(line);
            }
            _ => {}
        }
    }
}

fn cut(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// An address without `user:password@`, which can pass for the site: `https://bank.com@evil.com`.
fn without_user(url: &str) -> std::borrow::Cow<'_, str> {
    let Some((scheme, rest)) = url.split_once("://") else { return url.into() };
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    match rest[..end].rfind('@') {
        Some(at) => format!("{scheme}://{}", &rest[at + 1..]).into(),
        None => url.into(),
    }
}

/// The host (and port) of an address, to say who is talking.
fn host_of(url: &str) -> &str {
    let authority = url.split_once("://").map_or("", |(_, rest)| rest.split(['/', '?', '#', '\\']).next().unwrap_or_default());
    authority.rsplit('@').next().unwrap_or_default()
}

/// `saveable`: the panel may keep this address and open it again. Another one is only shown, cut.
fn address_event(url: &Value) -> Value {
    let url = without_user(url.as_str().unwrap_or_default());
    let saveable = super::is_panel_url(&url);
    let shown = if saveable { url.into_owned() } else { cut(&url, MAX_SHOWN_CHARS) };
    json!({ "kind": "page", "url": shown, "saveable": saveable })
}

fn page_event(history: &Value) -> Option<Value> {
    let entries = history["entries"].as_array()?;
    let index = history["currentIndex"].as_u64()? as usize;
    let current = entries.get(index)?;
    let mut event = address_event(&current["url"]);
    event["title"] = cut(current["title"].as_str().unwrap_or_default(), MAX_SHOWN_CHARS).into();
    // The blank page every panel starts from is not a place to go back to.
    event["back"] = entries[..index].iter().any(|e| e["url"] != "about:blank").into();
    event["forward"] = (index + 1 < entries.len()).into();
    Some(event)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(input: Value) -> (&'static str, Value) {
        serde_json::from_value::<Input>(input).unwrap().command()
    }

    #[test]
    fn input_becomes_protocol_commands() {
        let (method, p) = command(json!({ "type": "key", "down": true, "key": "a", "code": "KeyA", "keyCode": 65, "text": "a", "modifiers": 0, "repeat": false }));
        assert_eq!((method, &p["type"], &p["text"]), ("Input.dispatchKeyEvent", &json!("keyDown"), &json!("a")));
        let (_, p) = command(json!({ "type": "key", "down": true, "key": "a", "code": "KeyA", "keyCode": 65, "text": null, "modifiers": 2, "repeat": false }));
        assert_eq!((&p["type"], p.get("text")), (&json!("rawKeyDown"), None), "Ctrl+A types nothing");
        let (_, p) = command(json!({ "type": "key", "down": false, "key": "a", "code": "KeyA", "keyCode": 65, "text": "a", "modifiers": 0, "repeat": false }));
        assert_eq!((&p["type"], p.get("text")), (&json!("keyUp"), None));
        let (_, p) = command(json!({ "type": "mouse", "action": "pressed", "x": 3.5, "y": 4, "button": "left", "buttons": 1, "clicks": 2, "modifiers": 0 }));
        assert_eq!((&p["type"], &p["clickCount"], &p["x"]), (&json!("mousePressed"), &json!(2), &json!(3.5)));
        assert_eq!(command(json!({ "type": "text", "text": "ñ" })), ("Input.insertText", json!({ "text": "ñ" })));
        assert!(serde_json::from_value::<Input>(json!({ "type": "evaluate", "expression": "1" })).is_err());
    }

    #[test]
    fn a_user_name_never_passes_for_the_site() {
        for (url, shown, host) in [
            ("https://bank.example-login@evil.example/x?a@b", "https://evil.example/x?a@b", "evil.example"),
            ("https://a@b:c@evil.example:8443", "https://evil.example:8443", "evil.example:8443"),
            ("https://ok.example/@user", "https://ok.example/@user", "ok.example"),
        ] {
            assert_eq!(address_event(&json!(url)), json!({ "kind": "page", "url": shown, "saveable": true }));
            assert_eq!(host_of(url), host);
        }
    }

    #[test]
    fn sizes_are_bounded() {
        let size = Size { width: 0, height: 99_999, scale: f64::NAN }.clamped();
        assert_eq!(size, Size { width: 1, height: MAX_SIDE, scale: 1.0 });
        assert_eq!(Size { width: 101, height: 50, scale: 1.5 }.screencast()["maxWidth"], 152);
    }
}
