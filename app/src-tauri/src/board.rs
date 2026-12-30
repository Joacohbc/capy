//! The live part of an agent's board (D69): a `WebKitWebView` of capy's own, not of Tauri, so it has
//! its own process and no access to capy's commands. It is placed over the gap the panel measures.
//! The code of a board is not trusted: no network, no navigation, no permissions and one channel,
//! `capy`, whose messages `capy_core::control::board` validates.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use capy_core::control::board::{Inbox, Message, Received, CSP};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use webkit2gtk::{
    NetworkProxyMode, NetworkProxySettings, PermissionRequestExt, PolicyDecisionExt, PolicyDecisionType, SettingsExt, UserContentManager,
    UserContentManagerExt, WebContext, WebContextExt, WebView, WebViewExt, WebsiteDataManagerExt,
};

/// Nothing listens there, so a request that got past every other limit goes nowhere.
const DEAD_PROXY: &str = "socks://127.0.0.1:1";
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
    Message { message: Message },
    /// Ctrl+wheel over it, which the page does not see either: positive to make it bigger.
    Zoom { steps: i32 },
    /// Its process ended: `flood` when capy ended it for sending too many messages.
    Ended { flood: bool },
}

#[derive(Serialize, Clone)]
struct BoardEvent<'a> {
    panel: &'a str,
    #[serde(flatten)]
    event: Event,
}

struct Stage {
    main: WebView,
    overlay: gtk::Overlay,
    boards: HashMap<String, WebView>,
    /// Where each view goes, in the window.
    places: Rc<RefCell<HashMap<gtk::Widget, gdk::Rectangle>>>,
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
    let had_focus = main.has_focus();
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
    overlay.connect_get_child_position(move |_, child| known.borrow().get(child).copied());
    Ok(Stage { main, overlay, boards: HashMap::new(), places })
}

fn emit(app: &AppHandle, panel: &str, event: Event) {
    let _ = app.emit("board", BoardEvent { panel, event });
}

fn build_view(app: &AppHandle, panel: &str, main: &WebView) -> WebView {
    let context = WebContext::new_ephemeral();
    let mut proxy = NetworkProxySettings::new(Some(DEAD_PROXY), &[]);
    context.website_data_manager().expect("every context has one").set_network_proxy_settings(NetworkProxyMode::Custom, Some(&mut proxy));
    let settings = webkit2gtk::Settings::new();
    settings.set_enable_webrtc(false);
    settings.set_enable_media_stream(false);
    settings.set_enable_developer_extras(false);
    settings.set_enable_html5_database(false);
    settings.set_enable_html5_local_storage(false);
    settings.set_javascript_can_open_windows_automatically(false);
    settings.set_javascript_can_access_clipboard(false);
    let channel = UserContentManager::new();
    channel.register_script_message_handler("capy");
    let view = WebView::builder().web_context(&context).settings(&settings).user_content_manager(&channel).default_content_security_policy(CSP).build();

    let inbox = RefCell::new(Inbox::default());
    let (handle, id, weak) = (app.clone(), panel.to_string(), view.downgrade());
    channel.connect_script_message_received(Some("capy"), move |_, result| {
        let text = result.js_value().map(|v| v.to_string()).unwrap_or_default();
        match inbox.borrow_mut().receive(&text) {
            Received::Message(message) => emit(&handle, &id, Event::Message { message }),
            Received::Ignored => {}
            Received::Flood => {
                if let Some(view) = weak.upgrade() {
                    view.terminate_web_process();
                    emit(&handle, &id, Event::Ended { flood: true });
                }
            }
        }
    });

    // Only the document capy gives it: `load_html` is a navigation to about:blank.
    view.connect_decide_policy(|_, decision, kind| {
        use webkit2gtk::{NavigationPolicyDecision, NavigationPolicyDecisionExt, URIRequestExt};
        let uri = decision.downcast_ref::<NavigationPolicyDecision>().and_then(|d| d.navigation_action()).and_then(|a| a.request()).and_then(|r| r.uri());
        if kind == PolicyDecisionType::NavigationAction && uri.as_deref() == Some("about:blank") {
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
    view.drag_dest_unset();

    let (handle, id) = (app.clone(), panel.to_string());
    view.connect_load_changed(move |_, event| {
        if event == webkit2gtk::LoadEvent::Finished {
            emit(&handle, &id, Event::Ready);
        }
    });
    let (handle, id) = (app.clone(), panel.to_string());
    view.connect_web_process_terminated(move |_, _| emit(&handle, &id, Event::Ended { flood: false }));

    // Its code can call `window.focus()`, so it can only take the keyboard after a click of the user.
    view.set_can_focus(false);
    let (handle, id) = (app.clone(), panel.to_string());
    view.connect_button_press_event(move |view, _| {
        if !view.has_focus() {
            view.set_can_focus(true);
            emit(&handle, &id, Event::Focused);
        }
        glib::Propagation::Proceed
    });
    view.connect_focus_out_event(|view, _| {
        view.set_can_focus(false);
        glib::Propagation::Proceed
    });
    let (handle, id, turned) = (app.clone(), panel.to_string(), std::cell::Cell::new(0.0));
    view.connect_scroll_event(move |_, event| {
        if !event.state().contains(gdk::ModifierType::CONTROL_MASK) {
            return glib::Propagation::Proceed;
        }
        let (left, steps) = zoom_steps(turned.get(), event.direction(), event.delta().1);
        turned.set(left);
        if steps != 0 {
            emit(&handle, &id, Event::Zoom { steps });
        }
        glib::Propagation::Stop
    });
    let main = main.clone();
    view.connect_key_press_event(move |_, event| {
        if !is_for_capy(event.state(), event.keyval()) {
            return glib::Propagation::Proceed;
        }
        main.grab_focus();
        main.event(event);
        glib::Propagation::Stop
    });
    view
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
    if !state.intersects(M::CONTROL_MASK | M::MOD1_MASK | M::SUPER_MASK | M::MOD4_MASK) {
        return false;
    }
    let edits = key.to_unicode().is_some_and(|c| "acvxyz".contains(c.to_ascii_lowercase()));
    !(edits && state.contains(M::CONTROL_MASK) && !state.intersects(M::MOD1_MASK | M::SUPER_MASK | M::MOD4_MASK))
}

/// Loads a document in the view of that panel, a new one or in place of the last one.
#[tauri::command]
pub async fn board_open(app: AppHandle, panel: String, document: String) -> Result<(), String> {
    on_stage(&app, move |app, stage| {
        remove(stage, &panel);
        let view = build_view(app, &panel, &stage.main);
        stage.overlay.add_overlay(&view);
        view.load_html(&document, None);
        stage.boards.insert(panel, view);
        Ok(())
    })
    .await
}

/// Shows the board over that part of the window, or hides it with no `rect`.
#[tauri::command]
pub async fn board_place(app: AppHandle, panel: String, rect: Option<Rect>, zoom: f64) -> Result<(), String> {
    on_stage(&app, move |_, stage| {
        let Some(board) = stage.boards.get(&panel) else { return Ok(()) };
        let Some(rect) = rect.filter(|r| r.width >= 1.0 && r.height >= 1.0) else {
            hide(&stage.main, board);
            return Ok(());
        };
        let place = gdk::Rectangle::new(rect.x.round() as i32, rect.y.round() as i32, rect.width.round() as i32, rect.height.round() as i32);
        stage.places.borrow_mut().insert(board.clone().upcast(), place);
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
pub async fn board_theme(app: AppHandle, panel: String, css: String) -> Result<(), String> {
    on_stage(&app, move |_, stage| {
        let Some(board) = stage.boards.get(&panel) else { return Ok(()) };
        let css = serde_json::to_string(&css).map_err(|e| e.to_string())?;
        let script = format!("document.getElementById('capy-theme').textContent={css}");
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
        let board = stage.boards.get(&panel).ok_or("ese tablero no está cargado")?;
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

/// Ends the board and its process.
#[tauri::command]
pub async fn board_close(app: AppHandle, panel: String) -> Result<(), String> {
    on_stage(&app, move |_, stage| {
        remove(stage, &panel);
        Ok(())
    })
    .await
}

fn hide(main: &WebView, view: &WebView) {
    let had_focus = view.has_focus();
    view.hide();
    if had_focus {
        main.grab_focus();
    }
}

fn remove(stage: &mut Stage, panel: &str) {
    let Some(board) = stage.boards.remove(panel) else { return };
    hide(&stage.main, &board);
    stage.overlay.remove(&board);
    stage.places.borrow_mut().remove(board.upcast_ref::<gtk::Widget>());
    board.terminate_web_process();
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdk::keys::constants as key;
    use gdk::ModifierType as M;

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
        for edits in [key::c, key::v, key::x, key::z, key::a] {
            assert!(!is_for_capy(M::CONTROL_MASK, edits));
        }
        assert!(!is_for_capy(M::CONTROL_MASK | M::SHIFT_MASK, key::Z));
        assert!(!is_for_capy(M::SHIFT_MASK, key::P));
        assert!(!is_for_capy(M::empty(), key::Return));
    }
}
