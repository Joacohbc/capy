//! The live part of an agent's board (D69): a `WebKitWebView` of capy's own, not of Tauri, so it has
//! its own process and no access to capy's commands. It is placed over the gap the panel measures.
//! The code of a board is not trusted: no network, no navigation, no permissions and one channel,
//! `capy`, whose messages `capy_core::control::board` validates.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use capy_core::control::board::{Guard, Inbox, Message, Names, Rate, Received, CSP};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use javascriptcore::ValueExt;
use webkit2gtk::{NetworkProxyMode, NetworkProxySettings, PermissionRequestExt, PolicyDecisionExt, PolicyDecisionType, SettingsExt, UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserScript, UserScriptInjectionTime, WebContext, WebContextExt, WebView, WebViewExt, WebsiteDataManagerExt};

/// Nothing listens there, so a request that got past every other limit goes nowhere.
/// `socks5` and not `socks`: that one ends up asking the name of the server to the DNS of the machine.
const DEAD_PROXY: &str = "socks5://127.0.0.1:1";
/// Parts of the engine that would reach the network past the policy, draw outside the view, or keep or
/// share data now that a board has an address: the engine ends the whole board for asking for a lock.
const TURNED_OFF: &[&str] = &[
    "LinkPreconnect", "LinkPreconnectEarlyHints", "LinkDNSPrefetch", "LinkPrefetch", "LinkPreload", "SpeculationRulesPrefetch",
    "InteractiveFormValidation", "DataListElement", "FullScreen", "AsyncClipboardAPI",
    "InputTypeColor", "InputTypeDate", "InputTypeDateTimeLocal", "InputTypeMonth", "InputTypeTime", "InputTypeWeek", "ScreenWakeLockAPI",
    "WebLocksAPI", "BroadcastChannel", "SharedWorker", "ServiceWorkers", "CacheAPI", "StorageAPI", "SessionStorage", "Cookie",
];
/// A board can take gigabytes in a second, so it is asked often.
const LOOK_EVERY: Duration = Duration::from_millis(200);
/// A window that is this long without a free moment is being kept busy by a board.
const MAX_STUCK: Duration = Duration::from_secs(2);
const PROCESSES: Names = Names { page: "WebKitWebProcess", shared: "WebKitNetworkProcess" };
/// `bridge.js`, and the world of its own where it runs.
const BRIDGE: &str = include_str!("../../src/boards/bridge.js");
const BRIDGE_WORLD: &str = "capy-bridge";
/// A board asks for a file only just after the user touched it.
const TOUCH: Duration = Duration::from_secs(2);
const PING_WAIT: Duration = Duration::from_secs(5);

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Event {
    Ready,
    /// The user clicked inside it.
    Focused,
    /// It had the keyboard and gave it back, because it hid.
    Released,
    Message { message: Message },
    /// Ctrl+wheel over it, which the page does not see either: positive to make it bigger.
    Zoom { steps: i32 },
    /// Its process ended: `flood` when capy ended it for sending too many messages.
    Ended { flood: bool },
}

#[derive(Serialize, Clone)]
struct BoardEvent<'a> {
    panel: &'a str,
    /// Which load of that panel: what the last one still says is not of the new one.
    load: u64,
    #[serde(flatten)]
    event: Event,
}

struct Stage {
    main: WebView,
    overlay: gtk::Overlay,
    boards: HashMap<String, Board>,
    watch: Arc<Watch>,
    watcher: Option<thread::Thread>,
    /// Where each view goes, in the window.
    places: Rc<RefCell<HashMap<gtk::Widget, gdk::Rectangle>>>,
}

/// What the thread that looks after the boards shares with the one of the window.
struct Watch {
    boards: AtomicUsize,
    guard: Mutex<Guard>,
}

struct Board {
    voice: Voice,
    /// The number of the last place it got: they can arrive in another order.
    placed: u64,
    view: WebView,
}

/// Tells the window what happens in one load of a board.
#[derive(Clone)]
struct Voice {
    app: AppHandle,
    panel: String,
    load: u64,
}

impl Voice {
    fn say(&self, event: Event) {
        let _ = self.app.emit("board", BoardEvent { panel: &self.panel, load: self.load, event });
    }
}

thread_local! {
    /// GTK objects never leave the main thread.
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

/// Runs `f` on the main thread with the stage and waits for its answer.
async fn on_stage<T: Send + 'static>(app: &AppHandle, f: impl FnOnce(&AppHandle, &mut Stage) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let window = app.get_webview_window("main").ok_or("no hay ventana")?;
    let (tx, rx) = mpsc::channel();
    let handle = app.clone();
    window
        .with_webview(move |webview| {
            let answer = STAGE.with_borrow_mut(|stage| {
                if stage.is_none() {
                    *stage = Some(build_stage(webview.inner())?);
                }
                f(&handle, stage.as_mut().expect("just built"))
            });
            let _ = tx.send(answer);
        })
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(PING_WAIT)).await.map_err(|e| e.to_string())?.map_err(|_| "la ventana no respondió")?
}

/// Puts capy's view inside a `GtkOverlay`, once, the first time a board opens.
fn build_stage(main: WebView) -> Result<Stage, String> {
    let parent = main.parent().and_then(|p| p.downcast::<gtk::Box>().ok()).ok_or("la ventana no admite tableros")?;
    let had_focus = main.is_focus();
    let overlay = gtk::Overlay::new();
    parent.remove(&main);
    overlay.add(&main);
    parent.pack_start(&overlay, true, true, 0);
    overlay.show();
    if had_focus {
        main.grab_focus();
    }
    let places: Rc<RefCell<HashMap<gtk::Widget, gdk::Rectangle>>> = Rc::default();
    let known = places.clone();
    // A page that loads again knows nothing of the boards it had, and could never end them.
    main.connect_load_changed(|_, event| {
        if event == webkit2gtk::LoadEvent::Committed {
            STAGE.with_borrow_mut(|stage| {
                let Some(stage) = stage else { return };
                for panel in stage.boards.keys().cloned().collect::<Vec<_>>() {
                    remove(stage, &panel);
                }
            });
        }
    });
    overlay.connect_get_child_position(move |_, child| known.borrow().get(child).copied());
    Ok(Stage { main, overlay, boards: HashMap::new(), watch: Arc::new(Watch { boards: AtomicUsize::new(0), guard: Mutex::new(Guard::new(&PROCESSES)) }), watcher: None, places })
}

fn build_view(voice: &Voice, main: &WebView) -> WebView {
    let context = WebContext::new_ephemeral();
    let mut proxy = NetworkProxySettings::new(Some(DEAD_PROXY), &[]);
    context.website_data_manager().expect("every context has one").set_network_proxy_settings(NetworkProxyMode::Custom, Some(&mut proxy));
    let settings = webkit2gtk::Settings::new();
    settings.set_enable_webrtc(false);
    settings.set_enable_media_stream(false);
    // Some formats open connections of their own, outside the policy and the proxy. Web Audio decodes them too.
    settings.set_enable_media(false);
    settings.set_enable_webaudio(false);
    // The card is shared with capy and the desktop: a drawing without end stops them all.
    settings.set_enable_webgl(false);
    settings.set_enable_developer_extras(false);
    settings.set_enable_html5_database(false);
    settings.set_enable_html5_local_storage(false);
    settings.set_javascript_can_open_windows_automatically(false);
    settings.set_javascript_can_access_clipboard(false);
    turn_off(&settings, TURNED_OFF);
    let channel = UserContentManager::new();
    channel.register_script_message_handler_in_world("capy", BRIDGE_WORLD);
    channel.add_script(&UserScript::for_world(BRIDGE, UserContentInjectedFrames::TopFrame, UserScriptInjectionTime::Start, BRIDGE_WORLD, &[], &[]));
    let view = WebView::builder().web_context(&context).settings(&settings).user_content_manager(&channel).default_content_security_policy(CSP).build();

    let inbox = RefCell::new(Inbox::default());
    let touched = Rc::new(Cell::new(None::<Instant>));
    let (window, weak, touch) = (voice.clone(), view.downgrade(), touched.clone());
    channel.connect_script_message_received(Some("capy"), move |_, result| {
        // Turning anything else into text would run the board's code in capy's process.
        let text = result.js_value().filter(|value| value.is_string()).map(|value| value.to_string()).unwrap_or_default();
        match inbox.borrow_mut().receive(&text) {
            Received::Message(Message::Open { .. }) if touch.get().is_none_or(|last| last.elapsed() > TOUCH) => {}
            Received::Message(message) => window.say(Event::Message { message }),
            Received::Ignored => {}
            Received::Flood => {
                // First why: ending the process says at once that it ended.
                window.say(Event::Ended { flood: true });
                if let Some(view) = weak.upgrade() {
                    view.terminate_web_process();
                }
            }
        }
    });

    // Only the document capy gives it, once: `load_html` is a navigation to its address.
    let (page, is_loaded) = (address(voice), Cell::new(false));
    // Each attempt to leave costs time of capy, although it goes nowhere.
    let (window, rate) = (voice.clone(), RefCell::new(Rate::default()));
    view.connect_decide_policy(move |view, decision, kind| {
        if rate.borrow_mut().is_over(Instant::now()) {
            decision.ignore();
            window.say(Event::Ended { flood: true });
            view.terminate_web_process();
            return true;
        }
        use webkit2gtk::{NavigationPolicyDecision, NavigationPolicyDecisionExt, URIRequestExt};
        let uri = decision.downcast_ref::<NavigationPolicyDecision>().and_then(|d| d.navigation_action()).and_then(|a| a.request()).and_then(|r| r.uri());
        if kind == PolicyDecisionType::NavigationAction && uri.as_deref() == Some(page.as_str()) && !is_loaded.replace(true) {
            decision.use_();
        } else {
            decision.ignore();
        }
        true
    });
    view.connect_permission_request(|_, request| {
        request.deny();
        true
    });
    view.connect_create(|_, _| None);
    view.connect_context_menu(|_, _, _, _| true);
    view.connect_script_dialog(|_, _| true);
    view.connect_print(|_, _| true);
    view.connect_enter_fullscreen(|_| true);
    view.connect_run_file_chooser(|_, request| {
        use webkit2gtk::FileChooserRequestExt;
        request.cancel();
        true
    });
    view.connect_run_color_chooser(|_, request| {
        use webkit2gtk::ColorChooserRequestExt;
        request.cancel();
        true
    });
    view.drag_dest_unset();
    // Nothing of a board can be dropped in a note, a terminal or another program.
    view.connect_drag_begin(|_, context| {
        let context = context.clone();
        glib::idle_add_local_once(move || context.drag_cancel());
    });
    // A tooltip is a window over the others, with the text of the board.
    view.connect_has_tooltip_notify(|view| {
        if view.has_tooltip() {
            view.set_has_tooltip(false);
        }
    });

    let window = voice.clone();
    view.connect_load_changed(move |_, event| {
        if event == webkit2gtk::LoadEvent::Finished {
            window.say(Event::Ready);
        }
    });
    let window = voice.clone();
    view.connect_web_process_terminated(move |_, _| window.say(Event::Ended { flood: false }));

    // Its code can call `window.focus()`, so it can only take the keyboard after a click of the user.
    view.set_can_focus(false);
    let (window, touch) = (voice.clone(), touched.clone());
    view.connect_button_press_event(move |view, _| {
        touch.set(Some(Instant::now()));
        if !view.has_focus() {
            view.set_can_focus(true);
            window.say(Event::Focused);
        }
        glib::Propagation::Proceed
    });
    view.connect_focus_out_event(|view, _| {
        view.set_can_focus(false);
        glib::Propagation::Proceed
    });
    let (window, turned) = (voice.clone(), Cell::new(0.0));
    view.connect_scroll_event(move |_, event| {
        if !event.state().contains(gdk::ModifierType::CONTROL_MASK) {
            return glib::Propagation::Proceed;
        }
        let (left, steps) = zoom_steps(turned.get(), event.direction(), event.delta().1);
        turned.set(left);
        if steps != 0 {
            window.say(Event::Zoom { steps });
        }
        glib::Propagation::Stop
    });
    let main = main.clone();
    let window = voice.clone();
    view.connect_key_press_event(move |_, event| {
        touched.set(Some(Instant::now()));
        if !is_for_capy(event.state(), event.keyval()) {
            return glib::Propagation::Proceed;
        }
        main.grab_focus();
        main.event(event);
        window.say(Event::Released);
        glib::Propagation::Stop
    });
    view
}

fn turn_off(settings: &webkit2gtk::Settings, names: &[&str]) {
    each_feature(Some(settings), |name| !names.contains(&name));
}

/// The address of a board, which nothing answers. Without one, the engine hides what an error says and
/// where it was. No two boards share it, so they cannot talk through what the engine keeps by origin.
fn address(voice: &Voice) -> String {
    let panel: String = voice.panel.bytes().map(|byte| format!("{byte:02x}")).collect();
    format!("capy-board://{panel}-{}/", voice.load)
}

/// Tells `stays` the name of each feature of the engine, which the binding does not have yet, and
/// turns off in `settings` the ones it refuses.
fn each_feature(settings: Option<&webkit2gtk::Settings>, mut stays: impl FnMut(&str) -> bool) {
    use glib::translate::ToGlibPtr;
    use std::ffi::{c_char, c_int, c_void, CStr};
    extern "C" {
        fn webkit_settings_get_all_features() -> *mut c_void;
        fn webkit_feature_list_get_length(list: *mut c_void) -> usize;
        fn webkit_feature_list_get(list: *mut c_void, index: usize) -> *mut c_void;
        fn webkit_feature_list_unref(list: *mut c_void);
        fn webkit_feature_get_identifier(feature: *mut c_void) -> *const c_char;
        fn webkit_settings_set_feature_enabled(settings: *mut webkit2gtk::ffi::WebKitSettings, feature: *mut c_void, enabled: c_int);
    }
    // SAFETY: the list is alive until its unref, and owns its features and their names.
    unsafe {
        let list = webkit_settings_get_all_features();
        for index in 0..webkit_feature_list_get_length(list) {
            let feature = webkit_feature_list_get(list, index);
            let is_off = CStr::from_ptr(webkit_feature_get_identifier(feature)).to_str().is_ok_and(|name| !stays(name));
            if let (true, Some(settings)) = (is_off, settings) {
                webkit_settings_set_feature_enabled(settings.to_glib_none().0, feature, 0);
            }
        }
        webkit_feature_list_unref(list);
    }
}

/// Wakes the thread that ends the boards that ask too much. From outside, because the engine only looks
/// at its own memory between two tasks, and from another thread, because what a board makes the engine
/// tell capy can keep this one busy for good.
fn look_after(stage: &mut Stage) {
    if let Some(watcher) = &stage.watcher {
        return watcher.unpark();
    }
    let watch = stage.watch.clone();
    let run = move || loop {
        let (is_free, mut asked) = (Arc::new(AtomicBool::new(true)), Instant::now());
        loop {
            let boards = watch.boards.load(Ordering::Relaxed);
            if boards == 0 {
                break;
            }
            if is_free.swap(false, Ordering::Relaxed) {
                asked = Instant::now();
                let is_free = is_free.clone();
                glib::MainContext::default().invoke_with_priority(glib::Priority::DEFAULT_IDLE, move || is_free.store(true, Ordering::Relaxed));
            }
            watch.guard.lock().unwrap_or_else(|e| e.into_inner()).look(&PROCESSES, boards, asked.elapsed() > MAX_STUCK);
            thread::sleep(LOOK_EVERY);
        }
        thread::park();
    };
    stage.watcher = thread::Builder::new().name("boards".into()).spawn(run).ok().map(|handle| handle.thread().clone());
}

/// What a turn of the wheel adds to `turned` → what is left for the next one, and the steps of zoom.
/// A trackpad sends parts of a notch.
fn zoom_steps(turned: f64, direction: gdk::ScrollDirection, delta: f64) -> (f64, i32) {
    let total = turned
        + match direction {
            gdk::ScrollDirection::Up => 1.0,
            gdk::ScrollDirection::Down => -1.0,
            gdk::ScrollDirection::Smooth => -delta,
            _ => 0.0,
        };
    (total.fract(), total.trunc() as i32)
}

/// Shortcuts of capy work with the keyboard inside a board, except the ones that edit its text.
fn is_for_capy(state: gdk::ModifierType, key: gdk::keys::Key) -> bool {
    use gdk::ModifierType as M;
    // Shift by itself is the start of a shortcut that is not known yet.
    let is_modifier = key.name().is_some_and(|name| ["Shift", "Control", "Alt", "Super", "Meta", "Hyper", "ISO_Level"].iter().any(|start| name.starts_with(start)));
    if is_modifier || !state.intersects(M::CONTROL_MASK | M::MOD1_MASK | M::SUPER_MASK | M::MOD4_MASK) {
        return false;
    }
    let editing = if state.contains(M::SHIFT_MASK) { "vz" } else { "acvxyz" };
    let moves = key.name().is_some_and(|name| ["Left", "Right", "Up", "Down", "Home", "End", "BackSpace", "Delete"].contains(&name.trim_start_matches("KP_")));
    let edits = moves || key.to_unicode().is_some_and(|c| editing.contains(c.to_ascii_lowercase()));
    !(edits && state.contains(M::CONTROL_MASK) && !state.intersects(M::MOD1_MASK | M::SUPER_MASK | M::MOD4_MASK))
}

/// Where `document.js` leaves room for the fonts.
const FONTS_SLOT: &str = r#"<style id="capy-fonts"></style>"#;

/// A face of capy's fonts: `path` is that of its file among the ones of the page.
#[derive(Deserialize)]
pub struct Font {
    family: String,
    weight: String,
    path: String,
}

/// The faces with their data inside. They are read here, so megabytes do not cross from capy's page.
fn font_css(app: &AppHandle, fonts: &[Font]) -> String {
    let files = app.asset_resolver();
    fonts.iter().filter_map(|font| Some(face_css(font, &files.get(font.path.clone())?.bytes))).collect()
}

fn face_css(Font { family, weight, .. }: &Font, data: &[u8]) -> String {
    format!("@font-face{{font-family:\"{family}\";font-weight:{weight};src:url(\"data:font/woff2;base64,{}\")}}", glib::base64_encode(data))
}


/// Loads a document in the view of that panel, a new one or in place of the last one.
#[tauri::command]
pub async fn board_open(app: AppHandle, panel: String, load: u64, document: String, fonts: Vec<Font>) -> Result<(), String> {
    let document = document.replacen(FONTS_SLOT, &format!("<style id=\"capy-fonts\">{}</style>", font_css(&app, &fonts)), 1);
    on_stage(&app, move |app, stage| {
        if stage.boards.get(&panel).is_some_and(|board| board.voice.load > load) {
            return Ok(());
        }
        remove(stage, &panel);
        if stage.boards.is_empty() {
            *stage.watch.guard.lock().unwrap_or_else(|e| e.into_inner()) = Guard::new(&PROCESSES);
        }
        let voice = Voice { app: app.clone(), panel: panel.clone(), load };
        let view = build_view(&voice, &stage.main);
        stage.overlay.add_overlay(&view);
        view.load_html(&document, Some(&address(&voice)));
        stage.boards.insert(panel, Board { voice, placed: 0, view });
        stage.watch.boards.store(stage.boards.len(), Ordering::Relaxed);
        look_after(stage);
        Ok(())
    })
    .await
}

/// Shows the board over that part of the window, or hides it with no `rect`.
#[tauri::command]
pub async fn board_place(app: AppHandle, panel: String, rect: Option<Rect>, zoom: f64, turn: u64) -> Result<(), String> {
    on_stage(&app, move |_, stage| {
        let Some(board) = stage.boards.get_mut(&panel).filter(|board| board.placed < turn) else { return Ok(()) };
        board.placed = turn;
        let Some((x, y, width, height)) = rect.and_then(pixels) else {
            hide(&stage.main, board);
            return Ok(());
        };
        let board = &board.view;
        stage.places.borrow_mut().insert(board.clone().upcast(), gdk::Rectangle::new(x, y, width, height));
        if board.zoom_level() != zoom {
            board.set_zoom_level(zoom.clamp(0.3, 4.0));
        }
        board.show();
        board.queue_resize();
        Ok(())
    })
    .await
}

/// Runs in the board only what capy writes: its theme.
#[tauri::command]
pub async fn board_theme(app: AppHandle, panel: String, css: String, fonts: Vec<Font>) -> Result<(), String> {
    let faces = font_css(&app, &fonts);
    on_stage(&app, move |_, stage| {
        let Some(Board { view: board, .. }) = stage.boards.get(&panel) else { return Ok(()) };
        let quoted = |css: &str| serde_json::to_string(css).map_err(|e| e.to_string());
        let mut script = format!("document.getElementById('capy-theme').textContent={};", quoted(&css)?);
        if !faces.is_empty() {
            script += &format!("document.getElementById('capy-fonts').textContent={};", quoted(&faces)?);
        }
        board.evaluate_javascript(&script, None, None, gio::Cancellable::NONE, |_| {});
        Ok(())
    })
    .await
}

/// Whether the board answers within 5 s. WebKit does not notice an endless loop by itself.
#[tauri::command]
pub async fn board_ping(app: AppHandle, panel: String) -> Result<bool, String> {
    let (tx, rx) = mpsc::channel();
    on_stage(&app, move |_, stage| {
        let board = &stage.boards.get(&panel).ok_or("ese tablero no está cargado")?.view;
        board.evaluate_javascript("1", None, None, gio::Cancellable::NONE, move |_| {
            let _ = tx.send(());
        });
        Ok(())
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(PING_WAIT).is_ok()).await.map_err(|e| e.to_string())
}

/// The file a board asks to open, with the same checks as `capy ui open`.
#[tauri::command]
pub fn board_file(path: String, line: Option<u32>, end: Option<u32>, folder: std::path::PathBuf) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let open = capy_core::control::find("open").ok_or("no existe el comando open")?;
    let args = serde_json::json!({ "path": path, "line": line, "end": end });
    capy_core::control::validate(open, args.as_object().cloned().unwrap_or_default(), &folder)
}

/// Ends that load of the board and its process, not the one that took its place.
#[tauri::command]
pub async fn board_close(app: AppHandle, panel: String, load: u64) -> Result<(), String> {
    on_stage(&app, move |_, stage| {
        if stage.boards.get(&panel).is_some_and(|board| board.voice.load == load) {
            remove(stage, &panel);
        }
        Ok(())
    })
    .await
}

/// The whole pixels inside `rect`, so the view never covers the border of its panel → x, y, width and height.
fn pixels(rect: Rect) -> Option<(i32, i32, i32, i32)> {
    let (x, y) = (rect.x.ceil(), rect.y.ceil());
    let (width, height) = ((rect.x + rect.width).floor() - x, (rect.y + rect.height).floor() - y);
    (width >= 1.0 && height >= 1.0).then_some((x as i32, y as i32, width as i32, height as i32))
}

fn hide(main: &WebView, board: &Board) {
    // `has_focus` is false while the user is in another window, and the keyboard would be lost on return.
    let had_focus = board.view.is_focus();
    board.view.hide();
    if had_focus {
        main.grab_focus();
        board.voice.say(Event::Released);
    }
}

fn remove(stage: &mut Stage, panel: &str) {
    let Some(board) = stage.boards.remove(panel) else { return };
    hide(&stage.main, &board);
    let board = board.view;
    stage.overlay.remove(&board);
    stage.places.borrow_mut().remove(board.upcast_ref::<gtk::Widget>());
    board.terminate_web_process();
    stage.watch.boards.store(stage.boards.len(), Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdk::keys::constants as key;
    use gdk::ModifierType as M;

    #[test]
    fn the_engine_still_has_what_is_turned_off() {
        let mut known = Vec::new();
        each_feature(None, |name| {
            known.push(name.to_string());
            true
        });
        let missing: Vec<_> = TURNED_OFF.iter().filter(|name| !known.iter().any(|one| one == *name)).collect();
        assert!(missing.is_empty(), "a new version renamed or removed them: {missing:?}");
    }

    #[test]
    fn a_font_goes_inside_the_board() {
        let font = Font { family: "Fira Code".into(), weight: "700".into(), path: "/a.woff2".into() };
        assert_eq!(face_css(&font, b"abc"), r#"@font-face{font-family:"Fira Code";font-weight:700;src:url("data:font/woff2;base64,YWJj")}"#);
        let page = include_str!("../../src/boards/document.js");
        assert!(page.contains(FONTS_SLOT), "the slot the document leaves");
    }

    #[test]
    fn a_view_stays_inside_its_gap() {
        let at = |x, width| pixels(Rect { x, y: 2.0, width, height: 5.0 });
        assert_eq!(at(1.0, 10.0), Some((1, 2, 10, 5)));
        assert_eq!(at(1.4, 10.0), Some((2, 2, 9, 5)));
        assert_eq!(at(1.6, 10.2), Some((2, 2, 9, 5)));
        assert_eq!(at(1.4, 1.0), None);
    }

    #[test]
    fn the_wheel_zooms_by_whole_notches() {
        use gdk::ScrollDirection as D;
        assert_eq!(zoom_steps(0.0, D::Up, 0.0), (0.0, 1));
        assert_eq!(zoom_steps(0.0, D::Down, 0.0), (0.0, -1));
        assert_eq!(zoom_steps(0.0, D::Smooth, 0.5), (-0.5, 0));
        assert_eq!(zoom_steps(-0.5, D::Smooth, 0.5), (0.0, -1));
        assert_eq!(zoom_steps(0.0, D::Left, 3.0), (0.0, 0));
    }

    #[test]
    fn capy_keeps_its_shortcuts_and_the_board_the_ones_that_edit_text() {
        assert!(is_for_capy(M::CONTROL_MASK | M::SHIFT_MASK, key::P));
        assert!(is_for_capy(M::MOD1_MASK, key::_1));
        assert!(is_for_capy(M::MOD4_MASK, key::c));
        assert!(is_for_capy(M::CONTROL_MASK | M::MOD1_MASK, key::c));
        assert!(is_for_capy(M::CONTROL_MASK, key::Tab));
        assert!(is_for_capy(M::CONTROL_MASK | M::SHIFT_MASK, key::ISO_Left_Tab));
        for edits in [key::c, key::v, key::x, key::z, key::a] {
            assert!(!is_for_capy(M::CONTROL_MASK, edits));
        }
        for moves in [key::Left, key::KP_Right, key::Home, key::BackSpace, key::Delete] {
            assert!(!is_for_capy(M::CONTROL_MASK, moves) && !is_for_capy(M::CONTROL_MASK | M::SHIFT_MASK, moves));
            assert!(is_for_capy(M::MOD1_MASK, moves));
        }
        assert!(!is_for_capy(M::CONTROL_MASK | M::SHIFT_MASK, key::Z));
        for shift_first in [key::A, key::C, key::X] {
            assert!(is_for_capy(M::CONTROL_MASK | M::SHIFT_MASK, shift_first));
        }
        for alone in [key::Shift_L, key::Control_R, key::Alt_L] {
            assert!(!is_for_capy(M::CONTROL_MASK | M::SHIFT_MASK, alone), "the shortcut is not complete");
        }
        assert!(!is_for_capy(M::SHIFT_MASK, key::P));
        assert!(!is_for_capy(M::empty(), key::Return));
    }
}
