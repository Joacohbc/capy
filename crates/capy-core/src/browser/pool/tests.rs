use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc::{self, Receiver};

use serde_json::Value;

use super::super::cdp::Decoder;
use super::super::{agent_profile, Action, Input, MouseAction, Outcome, Sink, Size, CLEAN};
use super::*;

const SIZE: Size = Size { width: 800, height: 600, scale: 1.0 };

/// A browser that answers every command and logs it; `events` writes what the test wants.
struct Fake {
    browser: Arc<Browser>,
    log: Receiver<Value>,
    events: Arc<Mutex<std::io::PipeWriter>>,
}

fn write(to: &Mutex<std::io::PipeWriter>, message: Value) {
    let mut bytes = message.to_string().into_bytes();
    bytes.push(0);
    let _ = lock(to).write_all(&bytes);
}

fn fake() -> Fake {
    let (mut commands, writer) = std::io::pipe().unwrap();
    let (reader, answers) = std::io::pipe().unwrap();
    let events = Arc::new(Mutex::new(answers));
    let out = events.clone();
    let (tx, log) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut decoder, mut chunk, mut pages) = (Decoder::default(), [0; 4096], 0);
        while let Ok(n @ 1..) = commands.read(&mut chunk) {
            for command in decoder.push(&chunk[..n]) {
                let result = match command["method"].as_str().unwrap() {
                    "Target.createTarget" => {
                        pages += 1;
                        json!({ "targetId": format!("T{pages}") })
                    }
                    "Target.attachToTarget" => json!({ "sessionId": command["params"]["targetId"].as_str().unwrap().replace('T', "S") }),
                    "Page.getNavigationHistory" => json!({ "currentIndex": 1, "entries": [{ "id": 1, "url": "about:blank", "title": "" }, { "id": 2, "url": "https://a.b/", "title": "A" }] }),
                    _ => json!({}),
                };
                write(&out, json!({ "id": command["id"], "result": result }));
                let _ = tx.send(command);
            }
        }
    });
    Fake { browser: Browser::connect(reader, writer, None), log, events }
}

impl Fake {
    fn event(&self, session: &str, method: &str, params: Value) {
        write(&self.events, json!({ "method": method, "sessionId": session, "params": params }));
    }

    fn expect(&self, method: &str) -> Value {
        loop {
            let command = self.log.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| panic!("no {method}"));
            if command["method"] == method {
                return command;
            }
        }
    }
}

fn sink() -> (Sink, Receiver<Value>) {
    let (tx, rx) = mpsc::channel();
    (Arc::new(move |event| drop(tx.send(event))), rx)
}

fn next(events: &Receiver<Value>, kind: &str) -> Value {
    loop {
        let event = events.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| panic!("no «{kind}» event"));
        if event["kind"] == kind {
            return event;
        }
    }
}

fn next_with(events: &Receiver<Value>, kind: &str, field: &str) -> Value {
    loop {
        let event = next(events, kind);
        if !event[field].is_null() {
            return event;
        }
    }
}

/// The page logged everything the test caused before this.
fn quiet(events: &Receiver<Value>, kind: &str) {
    std::thread::sleep(Duration::from_millis(100));
    assert!(events.try_iter().all(|e| e["kind"] != kind), "unexpected «{kind}»");
}

fn viewer(id: &str, sink: Sink) -> Viewer {
    Viewer { id: id.into(), size: SIZE, sink }
}

/// What the commands do.
fn open(pool: &Pool, panel: &str, browser: &str, profile: &str, url: &str, viewer: Viewer) -> Result<(), String> {
    pool.expect(panel, &viewer.id);
    pool.open(panel, browser, profile, url, viewer)
}

fn close(pool: &Pool, panel: &str) {
    pool.forget(panel);
    pool.close(panel);
}

struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Root {
        let dir = std::env::temp_dir().join(format!("capy-browser-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Root(dir)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn key() -> Key {
    ("chrome".into(), "default".into())
}

/// A pool whose browser is the fake one, with `panels` open.
fn pool(root: &Root, fake: &Fake, panels: &[&str]) -> (Arc<Pool>, Vec<Receiver<Value>>) {
    let pool = Pool::new(root.0.clone());
    lock(&pool.state).browsers.insert(key(), fake.browser.clone());
    let events = panels
        .iter()
        .map(|panel| {
            let (sink, events) = sink();
            open(&pool, panel, "chrome", "default", "https://a.b/", viewer("v1", sink)).unwrap();
            events
        })
        .collect();
    (pool, events)
}

#[test]
fn pictures_wait_for_the_panel_to_take_them() {
    let (root, fake) = (Root::new("frames"), fake());
    let (pool, events) = pool(&root, &fake, &["p1"]);
    let tab = pool.tab("p1").unwrap();
    assert!(tab.take_frame().is_empty());
    fake.event("S1", "Page.screencastFrame", json!({ "data": "aG9sYQ==", "sessionId": 7 }));
    next(&events[0], "frame");
    assert_eq!(tab.take_frame(), b"hola");
    assert_eq!(fake.expect("Page.screencastFrameAck")["params"]["sessionId"], 7);
    assert!(tab.take_frame().is_empty(), "a picture is taken once");
    // Replaced before the panel took it: still acknowledged, or the browser would stop sending.
    for number in [8, 9] {
        fake.event("S1", "Page.screencastFrame", json!({ "data": "aG9sYQ==", "sessionId": number }));
        next(&events[0], "frame");
    }
    tab.take_frame();
    for number in [8, 9] {
        assert_eq!(fake.expect("Page.screencastFrameAck")["params"]["sessionId"], number);
    }
}

#[test]
fn a_page_reports_where_it_is_and_what_it_asks_for() {
    let (root, fake) = (Root::new("events"), fake());
    let (_pool, events) = pool(&root, &fake, &["p1"]);
    fake.event("S1", "Page.frameNavigated", json!({ "frame": { "id": "T1" } }));
    let page = next_with(&events[0], "page", "title");
    assert_eq!((&page["url"], &page["back"], &page["forward"]), (&json!("https://a.b/"), &json!(false), &json!(false)), "about:blank is not a place to go back to");
    // Only what the user clicked, and only addresses a panel may open.
    for (url, gesture) in [("https://ad.example/", false), ("file:///etc/passwd", true), ("https://ok.example/", true)] {
        fake.event("S1", "Page.windowOpen", json!({ "url": url, "userGesture": gesture }));
    }
    assert_eq!(next(&events[0], "popup")["url"], "https://ok.example/");
    fake.event("S1", "Page.javascriptDialogOpening", json!({ "type": "prompt", "message": "?" }));
    assert_eq!(fake.expect("Page.handleJavaScriptDialog")["params"]["accept"], false);
    fake.event("S1", "Page.javascriptDialogOpening", json!({ "type": "confirm", "message": "¿Seguro?" }));
    assert_eq!(next(&events[0], "dialog")["message"], "¿Seguro?");
}

#[test]
fn files_go_only_to_the_field_that_asked() {
    let (root, fake) = (Root::new("files"), fake());
    let (pool, events) = pool(&root, &fake, &["p1"]);
    let tab = pool.tab("p1").unwrap();
    let ask = || {
        fake.event("S1", "Page.fileChooserOpened", json!({ "backendNodeId": 9, "mode": "selectSingle" }));
        let asked = next(&events[0], "files");
        assert_eq!(asked["multiple"], false);
        asked["request"].as_u64().unwrap()
    };
    std::fs::create_dir_all(&root.0).unwrap();
    let file = root.0.join("a.png").display().to_string();
    std::fs::write(&file, "x").unwrap();
    assert!(tab.choose_files(ask(), &[file.clone(), file.clone()]).is_err());
    for bad in ["relative.png", "/does/not/exist", "/tmp"] {
        assert!(tab.choose_files(ask(), &[bad.into()]).is_err(), "{bad}");
    }
    let request = ask();
    tab.choose_files(request, &[file.clone()]).unwrap();
    assert_eq!(fake.expect("DOM.setFileInputFiles")["params"], json!({ "files": [file.clone()], "backendNodeId": 9 }));
    tab.choose_files(request, &[file.clone()]).unwrap();
    // Another field asked since, or the page is another one.
    let (old, _new) = (ask(), ask());
    tab.choose_files(old, &[file.clone()]).unwrap();
    let left = ask();
    fake.event("S1", "Page.frameNavigated", json!({ "frame": { "id": "T1", "url": "https://other.example/" } }));
    while next(&events[0], "page")["url"] != "https://other.example/" {}
    fake.expect("Page.getNavigationHistory");
    tab.choose_files(left, &[file]).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert!(fake.log.try_iter().all(|c| c["method"] != "DOM.setFileInputFiles"), "nothing asked for files");
}

#[test]
fn a_hidden_panel_stops_comes_back_and_is_finally_unloaded() {
    let (root, fake) = (Root::new("hidden"), fake());
    let (pool, _events) = pool(&root, &fake, &["p1", "p2"]);
    let first = pool.tab("p1").unwrap();
    first.hide(None).unwrap();
    fake.expect("Page.stopScreencast");
    assert!(pool.sweep(HIDDEN_LIMIT).is_some_and(|wait| wait <= HIDDEN_LIMIT), "p1 is due later");

    let (sink, events) = sink();
    open(&pool, "p1", "chrome", "default", "https://other/", viewer("v2", sink)).unwrap();
    assert!(Arc::ptr_eq(&first, &pool.tab("p1").unwrap()), "the loaded page came back");
    next(&events, "page");
    assert_eq!(pool.sweep(Duration::ZERO), None, "nothing is hidden");

    first.hide(None).unwrap();
    assert_eq!(pool.sweep(Duration::ZERO), None);
    assert!(pool.tab("p1").is_err() && pool.tab("p2").is_ok());
    assert_eq!(fake.expect("Target.closeTarget")["params"]["targetId"], "T1");

    close(&pool, "p2");
    fake.expect("Browser.close");
    assert!(lock(&pool.state).browsers.is_empty(), "the browser goes with its last panel");
}

#[test]
fn a_browser_that_dies_tells_its_panels() {
    let (root, fake) = (Root::new("dead"), fake());
    let (pool, events) = pool(&root, &fake, &["p1"]);
    write(&fake.events, json!({ "method": "Target.detachedFromTarget", "params": { "sessionId": "S1" } }));
    assert_eq!(next(&events[0], "closed")["reason"], "crash");
    assert!(pool.live_tab("p1", &key()).is_none());
}

#[test]
fn a_crashed_page_is_replaced_when_opened_again() {
    let (root, fake) = (Root::new("crash"), fake());
    let (pool, events) = pool(&root, &fake, &["p1", "p2"]);
    write(&fake.events, json!({ "method": "Target.targetCrashed", "params": { "targetId": "T1" } }));
    assert_eq!(next(&events[0], "closed")["reason"], "crash");
    let (sink, _events) = sink();
    open(&pool, "p1", "chrome", "default", "https://a.b/", viewer("v2", sink)).unwrap();
    assert_eq!(pool.tab("p1").unwrap().target, "T3", "a new page");
    assert_eq!(pool.tab("p2").unwrap().target, "T2", "the others stay");
}

#[test]
fn pages_capy_did_not_open_are_closed_and_offered_to_the_clicked_panel() {
    let (root, fake) = (Root::new("strangers"), fake());
    let (pool, events) = pool(&root, &fake, &["p1", "p2"]);
    let target = |method: &str, id: &str, url: &str, opener: Option<&str>| {
        let mut info = json!({ "targetId": id, "type": "page", "url": url });
        if let Some(opener) = opener {
            info["openerId"] = opener.into();
        }
        write(&fake.events, json!({ "method": method, "params": { "targetInfo": info } }));
    };
    let click = |panel: &str| {
        for action in [MouseAction::Pressed, MouseAction::Released] {
            pool.tab(panel).unwrap().input(Input::Mouse { action, x: 1.0, y: 1.0, button: "middle".into(), buttons: 0, clicks: 1, modifiers: 0 }).unwrap();
        }
    };
    target("Target.targetCreated", "FIRST", "about:blank", None);
    target("Target.targetInfoChanged", "T1", "https://a.b/", None);
    // Nobody clicked: closed, and no panel opens.
    target("Target.targetCreated", "X1", "https://ad.example/", None);
    assert_eq!(fake.expect("Target.closeTarget")["params"]["targetId"], "X1", "neither the first page nor ours");
    quiet(&events[0], "popup");
    click("p2");
    target("Target.targetCreated", "X2", "https://link.example/", None);
    target("Target.targetInfoChanged", "X2", "https://link.example/", None);
    assert_eq!(fake.expect("Target.closeTarget")["params"]["targetId"], "X2");
    assert_eq!(next(&events[1], "popup")["url"], "https://link.example/");
    // One click opens one panel; a page with an opener was announced already.
    target("Target.targetCreated", "X3", "https://more.example/", None);
    assert_eq!(fake.expect("Target.closeTarget")["params"]["targetId"], "X3");
    quiet(&events[1], "popup");
    click("p2");
    target("Target.targetCreated", "X4", "", Some("T2"));
    assert_eq!(fake.expect("Target.closeTarget")["params"]["targetId"], "X4");
    quiet(&events[1], "popup");
    quiet(&events[0], "popup");
}

#[test]
fn the_page_leaves_plain_http_and_its_real_address_is_always_told() {
    let (root, fake) = (Root::new("http"), fake());
    let (_pool, events) = pool(&root, &fake, &["p1"]);
    let paused = |frame: &str, url: &str| fake.event("S1", "Fetch.requestPaused", json!({ "requestId": url, "frameId": frame, "request": { "url": url } }));
    paused("T1", "http://plain.example/x?y=1");
    let sent = fake.expect("Fetch.fulfillRequest");
    assert_eq!((&sent["params"]["responseCode"], &sent["params"]["responseHeaders"][0]["value"]), (&json!(307), &json!("https://plain.example/x?y=1")));
    for (frame, url) in [("T1", "http://localhost:3000/"), ("OTHER", "http://plain.example/")] {
        paused(frame, url);
        assert_eq!(fake.expect("Fetch.continueRequest")["params"]["requestId"], url);
    }
    let long = format!("https://a.b/{}", "x".repeat(100_000));
    for (url, saveable) in [("https://ok.example/", true), ("blob:https://a.b/1", false), (&long, false)] {
        fake.event("S1", "Page.navigatedWithinDocument", json!({ "frameId": "T1", "url": url }));
        let page = loop {
            let page = next(&events[0], "page");
            if page["title"].is_null() {
                break page;
            }
        };
        assert_eq!(page["saveable"], saveable, "{url:.40}");
        assert!(url.starts_with(page["url"].as_str().unwrap()) && page["url"].as_str().unwrap().len() <= 2048);
    }
}

#[test]
fn a_late_goodbye_does_not_hide_the_panel_that_came_back() {
    let (root, fake) = (Root::new("late"), fake());
    let (pool, _events) = pool(&root, &fake, &["p1"]);
    let (sink, _events) = sink();
    open(&pool, "p1", "chrome", "default", "https://a.b/", viewer("v2", sink)).unwrap();
    pool.hide("p1", Some("v1"));
    assert!(pool.tab("p1").unwrap().hidden_since().is_none());
    pool.hide("p1", Some("v2"));
    assert!(pool.tab("p1").unwrap().hidden_since().is_some());
}

#[test]
fn hiding_a_prefix_hides_only_those_panels() {
    let (root, fake) = (Root::new("hide-of"), fake());
    let (pool, _events) = pool(&root, &fake, &["a/p", "a/q", "b/p"]);
    pool.hide_of("a/");
    assert!(pool.tab("a/p").unwrap().hidden_since().is_some());
    assert!(pool.tab("a/q").unwrap().hidden_since().is_some());
    assert!(pool.tab("b/p").unwrap().hidden_since().is_none(), "another client's panel stays visible");
}

#[test]
fn what_a_hidden_page_asks_waits_for_the_panel() {
    let (root, fake) = (Root::new("ask"), fake());
    let (pool, old) = pool(&root, &fake, &["p1"]);
    pool.hide("p1", None);
    fake.event("S1", "Page.fileChooserOpened", json!({ "backendNodeId": 9, "mode": "selectSingle" }));
    fake.event("S1", "Page.javascriptDialogOpening", json!({ "type": "confirm", "message": format!("¿Seguro?{}", " ".repeat(20_000)), "url": "https://a.b:8443/x?y" }));
    next(&old[0], "dialog");
    let show = |id: &str| {
        let (sink, events) = sink();
        open(&pool, "p1", "chrome", "default", "https://a.b/", viewer(id, sink)).unwrap();
        events
    };
    let events = show("v2");
    assert_eq!(next(&events, "files")["multiple"], false);
    let dialog = next(&events, "dialog");
    assert_eq!((dialog["message"].as_str().unwrap().chars().count(), &dialog["from"]), (10_000, &json!("a.b:8443")));
    pool.tab("p1").unwrap().answer_dialog(true).unwrap();
    let events = show("v3");
    next(&events, "page");
    quiet(&events, "dialog");
}

#[test]
fn a_clean_session_outlives_its_unloaded_page() {
    let (root, fake) = (Root::new("resting"), fake());
    let pool = Pool::new(root.0.clone());
    let clean: Key = ("chrome".into(), CLEAN.into());
    lock(&pool.state).browsers.insert(clean.clone(), fake.browser.clone());
    let show = || open(&pool, "p1", "chrome", CLEAN, "https://a.b/", viewer("v1", sink().0)).unwrap();
    show();
    pool.hide("p1", None);
    pool.sweep(Duration::ZERO);
    assert!(pool.tab("p1").is_err() && lock(&pool.state).browsers.contains_key(&clean), "the page goes, its session stays");
    show();
    pool.hide("p1", None);
    pool.sweep(Duration::ZERO);
    close(&pool, "p1");
    assert!(lock(&pool.state).browsers.is_empty());
}

#[test]
fn the_clean_session_of_a_client_that_left_ends() {
    let (root, fake) = (Root::new("left"), fake());
    let pool = Pool::new(root.0.clone());
    let clean: Key = ("chrome".into(), CLEAN.into());
    lock(&pool.state).browsers.insert(clean.clone(), fake.browser.clone());
    let show = |panel: &str| open(&pool, panel, "chrome", CLEAN, "https://a.b/", viewer("v1", sink().0)).unwrap();
    let is_open = || lock(&pool.state).browsers.contains_key(&clean);
    show("1/resting");
    pool.hide("1/resting", None);
    pool.sweep(Duration::ZERO);
    show("1/hidden");
    show("2/p");
    pool.leave("1/");
    pool.sweep(Duration::ZERO);
    assert!(is_open(), "the other client is still there");
    assert!(lock(&pool.state).resting.is_empty() && pool.tab("1/hidden").is_err());
    pool.leave("2/");
    assert!(is_open(), "it can come back for a while");
    pool.sweep(Duration::ZERO);
    assert!(!is_open() && lock(&pool.state).current.is_empty());
}

#[test]
fn a_failed_open_keeps_the_clean_session() {
    let (root, fake) = (Root::new("full"), fake());
    let pool = Pool::new(root.0.clone());
    let clean: Key = ("chrome".into(), CLEAN.into());
    lock(&pool.state).browsers.insert(clean.clone(), fake.browser.clone());
    lock(&pool.state).resting.insert("p1".into(), clean.clone());
    for n in 0..MAX_PANELS {
        open(&pool, &format!("x{n}"), "chrome", CLEAN, "https://a.b/", viewer("v1", sink().0)).unwrap();
    }
    assert!(open(&pool, "p1", "chrome", CLEAN, "https://a.b/", viewer("v1", sink().0)).unwrap_err().contains("demasiados"));
    for n in 0..MAX_PANELS {
        close(&pool, &format!("x{n}"));
    }
    assert!(lock(&pool.state).browsers.contains_key(&clean), "p1 still has its session");
}

#[test]
fn the_pages_of_who_left_make_room_for_others() {
    let (root, fake) = (Root::new("left"), fake());
    let (pool, _events) = pool(&root, &fake, &["here/p"]);
    let add = |panel: &str| open(&pool, panel, "chrome", "default", "https://a.b/", viewer("v1", sink().0));
    for n in 1..MAX_PANELS {
        add(&format!("gone/{n}")).unwrap();
    }
    assert!(add("here/q").unwrap_err().contains("demasiados"), "they are still there");
    pool.leave("gone/");
    let other: Key = ("chrome".into(), "work".into());
    lock(&pool.state).browsers.insert(other.clone(), fake.browser.clone());
    add("here/q").unwrap();
    assert!(!lock(&pool.state).browsers.contains_key(&other), "it has no page left");
    assert!(pool.tab("here/p").is_ok() && pool.tab("here/q").is_ok());
    assert_eq!(lock(&pool.state).panels.len(), 2);
}

#[test]
fn nothing_opens_while_capy_closes() {
    let (root, fake) = (Root::new("closing"), fake());
    let (pool, _events) = pool(&root, &fake, &["p1"]);
    pool.shutdown();
    assert!(open(&pool, "p2", "chrome", "default", "https://a.b/", viewer("v1", sink().0)).unwrap_err().contains("cerrando"));
    assert!(lock(&pool.state).browsers.is_empty());
}

#[test]
fn an_open_that_waited_too_long_does_nothing() {
    let (root, fake) = (Root::new("stale"), fake());
    let (pool, _events) = pool(&root, &fake, &["p1"]);
    let late = |panel: &str, id: &str| pool.open(panel, "chrome", "default", "https://a.b/", viewer(id, sink().0));
    pool.expect("p1", "v3");
    late("p1", "v2").unwrap();
    pool.hide("p1", Some("v2"));
    assert!(pool.tab("p1").unwrap().hidden_since().is_none(), "v2 never took over");
    pool.expect("p2", "v1");
    close(&pool, "p2");
    late("p2", "v1").unwrap();
    assert!(pool.tab("p2").is_err(), "closed before its turn");
    pool.forget("p1");
    pool.expect("p1", "v4");
    late("p1", "v4").unwrap();
    pool.close("p1");
    assert!(pool.tab("p1").is_ok(), "the close was of before it opened again");
}

#[test]
fn a_panel_shown_during_sign_in_waits_for_it() {
    let root = Root::new("signin");
    let pool = Pool::new(root.0.clone());
    let key = key();
    lock(&pool.state).signing_in.insert(key.clone());
    let signing = SigningIn { pool: &pool, key: &key };
    let (sink, events) = sink();
    open(&pool, "p1", "chrome", "default", "https://a.b/", viewer("v1", sink)).unwrap();
    assert_eq!(next(&events, "closed")["reason"], "signIn");
    drop(signing);
    assert!(lock(&pool.state).signing_in.is_empty());
}

#[test]
fn bad_addresses_profiles_and_browsers_are_rejected() {
    let root = Root::new("reject");
    let pool = Pool::new(root.0.clone());
    let refused = |browser: &str, profile: &str, url: &str| open(&pool, "p", browser, profile, url, viewer("v1", sink().0)).unwrap_err();
    assert!(refused("chrome", "default", "file:///etc/passwd").contains("https"));
    assert!(refused("netscape", "default", "https://a.b/").contains("desconocido"));
    assert!(pool.sign_in("chrome", CLEAN, "https://a.b/").is_err());
    assert!(open_profile(&root.0, &("chrome".into(), "../x".into())).is_err());
    assert!(pool.tab("p").is_err());
}

#[test]
fn a_profile_is_private_and_used_once_and_a_clean_one_is_deleted() {
    let root = Root::new("profiles");
    let dir = open_profile(&root.0, &key()).unwrap();
    assert_eq!(std::fs::metadata(&dir.path).unwrap().permissions().mode() & 0o777, 0o700);
    assert!(open_profile(&root.0, &key()).err().unwrap().contains("en uso"));
    let kept = dir.path.clone();
    drop(dir);
    assert!(kept.exists() && open_profile(&root.0, &key()).is_ok());
    assert_eq!(Pool::new(root.0.clone()).profiles("chrome"), ["default"]);

    let clean = open_profile(&root.0, &("chrome".into(), CLEAN.into())).unwrap();
    let path = clean.path.clone();
    let abandoned = root.0.join(".clean-4194999-chrome");
    std::fs::create_dir(&abandoned).unwrap();
    sweep_clean(&root.0);
    assert!(path.exists() && !abandoned.exists(), "only sessions of dead processes are swept");
    drop(clean);
    assert!(!path.exists());
    assert_ne!(open_profile(&root.0, &("chrome".into(), CLEAN.into())).unwrap().path, path, "never the folder of an earlier session");
}

/// Drives an installed browser: `cargo test -p capy-core real_browser -- --ignored --nocapture`.
#[test]
#[ignore = "needs an installed Chromium browser"]
fn real_browser_draws_types_and_exits() {
    use std::net::TcpListener;
    let id = super::super::CATALOG.iter().find(|c| installed(c.id).is_ok()).expect("no browser").id;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let _ = stream.read(&mut [0; 4096]);
            let body = "<title>Prueba</title><style>@keyframes m{to{left:700px}}</style><div style='position:fixed;top:400px;width:50px;height:50px;background:red;animation:m 1s linear infinite'></div><input id=i autofocus style='position:fixed;left:0;top:0;width:300px;height:80px' oninput='document.title=this.value'><button style='position:fixed;left:0;top:100px;width:200px;height:50px' onclick=\"window.open('https://example.com/')\">x</button><a href='/link' style='position:fixed;left:0;top:300px;width:200px;height:50px'>l</a><input type=file style='position:fixed;left:0;top:200px;width:200px;height:50px'>";
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    let root = Root::new("real");
    let pool = Pool::new(root.0.clone());
    let ((one, first), (two, second)) = (sink(), sink());
    let started = Instant::now();
    open(&pool, "p1", id, "default", &url, viewer("v1", one)).unwrap();
    open(&pool, "p2", id, "default", &url, viewer("v1", two)).unwrap();
    // Both draw at once, though only one window of a browser can have the focus.
    for (panel, events) in [("p1", &first), ("p2", &second)] {
        next(events, "frame");
        let image = pool.tab(panel).unwrap().take_frame();
        assert!(image.starts_with(&[0xff, 0xd8]), "not a JPEG");
    }
    println!("{id}: two panels drawn in {:?}", started.elapsed());
    while next_with(&first, "page", "title")["title"] != "Prueba" {}

    let tab = pool.tab("p1").unwrap();
    // The page animates faster than the panel takes pictures: they must keep coming.
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(120));
        first.try_iter().for_each(drop);
        tab.take_frame();
        next(&first, "frame");
    }
    let evaluate = |expression: &str| {
        let client = lock(&pool.state).browsers.values().next().unwrap().client.clone();
        client.call(&tab.session, "Runtime.evaluate", json!({ "expression": expression, "awaitPromise": true, "returnByValue": true })).unwrap()["result"]["value"].clone()
    };
    assert_eq!(evaluate("Promise.all(['geolocation','microphone','notifications'].map((name) => navigator.permissions.query({ name }).then((p) => p.state))).then(String)"), "denied,denied,denied");
    let press = |x: f64, y: f64| {
        for (action, buttons) in [(super::super::MouseAction::Pressed, 1), (super::super::MouseAction::Released, 0)] {
            tab.input(Input::Mouse { action, x, y, button: "left".into(), buttons, clicks: 1, modifiers: 0 }).unwrap();
        }
    };
    press(50.0, 40.0);
    tab.input(Input::Text { text: "ñandú".into() }).unwrap();
    let key = |key: &str, code: &str, key_code: u32, text: Option<&str>, modifiers: u32| {
        for down in [true, false] {
            tab.input(Input::Key { down, key: key.into(), code: code.into(), key_code, text: text.map(Into::into), modifiers, repeat: false }).unwrap();
        }
    };
    key("s", "KeyS", 83, Some("s"), 0);
    key("a", "KeyA", 65, None, 2);
    let copied = (0..50).find_map(|_| {
        std::thread::sleep(Duration::from_millis(50));
        tab.copy().ok().filter(|text| !text.is_empty())
    });
    assert_eq!(copied.as_deref(), Some("ñandús"));
    press(50.0, 120.0);
    assert_eq!(next(&first, "popup")["url"], "https://example.com/");
    press(30.0, 215.0);
    next(&first, "files");
    for action in [MouseAction::Pressed, MouseAction::Released] {
        tab.input(Input::Mouse { action, x: 50.0, y: 320.0, button: "middle".into(), buttons: 0, clicks: 1, modifiers: 0 }).unwrap();
    }
    assert_eq!(next(&first, "popup")["url"], format!("{url}link"), "a middle click opens a panel");
    assert!(tab.copy().is_ok(), "the page still answers");
    // A page killed for lack of memory: its panel opens a new one and the browser goes on.
    let renderers = |of: u32| {
        let processes = std::fs::read_dir("/proc").unwrap().flatten().filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok());
        let ours = root.0.display().to_string();
        let read = |pid: i32, file: &str| std::fs::read_to_string(format!("/proc/{pid}/{file}")).unwrap_or_default();
        assert!(read(of as i32, "cmdline").contains(&ours));
        let mine = |pid: &i32| read(*pid, "cmdline").contains("--type=renderer") && std::iter::successors(Some(*pid), |p| read(*p, "stat").rsplit_once(") ")?.1.split(' ').nth(1)?.parse().ok()).take(6).any(|p| p == of as i32);
        processes.filter(mine).collect::<Vec<_>>()
    };
    let browser_pid = lock(&pool.state).browsers.values().next().and_then(|b| lock(&b.process).as_ref().map(|(c, _)| c.id())).unwrap();
    for pid in renderers(browser_pid) {
        // SAFETY: a page of the browser this test started.
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }
    assert_eq!(next(&first, "closed")["reason"], "crash");
    let (one, first) = sink();
    open(&pool, "p1", id, "default", &url, viewer("v2", one)).unwrap();
    next(&first, "frame");

    let pid = browser_pid;
    close(&pool, "p1");
    assert!(Path::new(&format!("/proc/{pid}")).exists(), "p2 still needs it");
    let closing = Instant::now();
    close(&pool, "p2");
    println!("closed in {:?}", closing.elapsed());
    assert!(!Path::new(&format!("/proc/{pid}")).exists());
}

/// capy killed without closing anything: the browser must not outlive it.
#[test]
#[ignore = "needs an installed Chromium browser"]
fn real_browser_exits_when_its_pipe_closes() {
    let id = super::super::CATALOG.iter().find(|c| installed(c.id).is_ok()).expect("no browser").id;
    let root = Root::new("orphan");
    let dir = open_profile(&root.0, &(id.into(), "default".into())).unwrap();
    let (mut child, reader, writer) = spawn_with_pipes(&installed(id).unwrap().1, &headless_args(&dir.path), &dir.lock).unwrap();
    std::thread::sleep(Duration::from_secs(2));
    assert!(child.try_wait().unwrap().is_none());
    drop((reader, writer, dir));
    assert!(open_profile(&root.0, &(id.into(), "default".into())).is_err() || child.try_wait().unwrap().is_some(), "locked while the browser is alive");
    let exited = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        child.try_wait().unwrap().is_some()
    });
    if !exited {
        let _ = child.kill();
    }
    assert!(exited);
}

#[test]
fn an_agent_needs_permission_and_reaches_only_its_own_page() {
    let (root, fake) = (Root::new("agent"), fake());
    let pool = Pool::new(root.0.clone());
    let (mine, others) = (agent_profile(7), agent_profile(8));
    lock(&pool.state).browsers.insert(("chrome".into(), mine.clone()), fake.browser.clone());
    let (tx, events) = sink();
    open(&pool, "p1", "chrome", &mine, "https://a.b/", viewer("v1", tx.clone())).unwrap();
    assert_eq!(next(&events, "closed")["reason"], "agent", "the panel asks the user first");
    assert!(pool.act(&mine, Action::Log).unwrap_err().contains("not allowed"));

    pool.allow(&mine, true);
    assert!(pool.act(&mine, Action::Log).unwrap_err().contains("web-open"));
    open(&pool, "p1", "chrome", &mine, "https://a.b/", viewer("v2", tx)).unwrap();
    fake.expect("Runtime.enable");
    fake.event("S1", "Runtime.consoleAPICalled", json!({ "type": "error", "args": [{ "type": "string", "value": "roto" }] }));
    fake.event("S1", "Page.windowOpen", json!({ "url": "https://c.d/", "userGesture": true }));
    while fake.expect("Page.navigate")["params"]["url"] != "https://c.d/" {}
    assert!(matches!(pool.act(&mine, Action::Log), Ok(Outcome::Text(text)) if text.contains("error: roto")));
    fake.event("S1", "Page.javascriptDialogOpening", json!({ "type": "confirm", "message": "¿Borrar?", "url": "https://a.b/" }));
    next(&events, "dialog");
    assert!(pool.act(&mine, Action::Shot).unwrap_err().contains("«¿Borrar?»"));

    pool.allow(&others, true);
    assert!(pool.act(&others, Action::Log).is_err(), "another terminal");
    pool.allow("default", true);
    assert!(!pool.is_allowed("default"), "a profile of the user is never given");
    pool.allow(&mine, false);
    assert!(pool.act(&mine, Action::Log).is_err(), "stopped");
    assert!(pool.sign_in("chrome", &mine, "https://a.b/").is_err());
}

#[test]
#[ignore = "needs an installed Chromium browser"]
fn real_browser_is_used_by_an_agent() {
    let id = super::super::first_installed().expect("no browser");
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let mut request = [0; 4096];
            let n = stream.read(&mut request).unwrap_or(0);
            let second = request[..n].starts_with(b"GET /two");
            let body = if second { "<title>Dos</title><p>segunda" } else {
                "<title>Uno</title><p>hola</p><form action=/two><label>Nombre <input name=n></label></form><input type=password value=secreto><select><option>rojo<option>azul</select>\
                 <button onclick=\"document.querySelector('p').textContent='pulsado'\">Pulsar</button><button onclick=\"document.querySelector('p').textContent=confirm('¿seguro?')\">Pregunta</button><div style='height:3000px'></div><a href=/two target=_blank>Más</a><script>console.error('aviso',{a:1});setTimeout(()=>{throw new Error('falla')})</script>"
            };
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    let root = Root::new("real-agent");
    let pool = Pool::new(root.0.clone());
    let profile = agent_profile(1);
    pool.allow(&profile, true);
    let (tx, _events) = sink();
    open(&pool, "p", id, &profile, &url, viewer("v", tx)).unwrap();
    // Nobody looks at it: an agent works in a tab in the background.
    pool.hide("p", None);
    let text = |outcome: Result<Outcome, String>| match outcome.unwrap() {
        Outcome::Text(text) => text,
        Outcome::Picture(_) => panic!("a picture"),
    };
    let act = |action: Action| pool.act(&profile, action);
    assert!(text(pool.arrive(&profile, &url, false)).contains("«Uno»"));
    let page = text(act(Action::Read { selector: None }));
    println!("{page}");
    for part in ["hola", "[1] input text \"Nombre\"", "(hidden)", "[3] select", "[4] button \"Pulsar\"", "[6] a \"Más\" → /two"] {
        assert!(page.contains(part), "{part}");
    }
    assert!(!page.contains("secreto"));
    let log = text(act(Action::Log));
    assert!(log.contains("error: aviso Object") && log.contains("Error: falla"), "{log}");

    text(act(Action::Click { target: "4".into() }));
    assert!(text(act(Action::Read { selector: Some("p".into()) })).contains("pulsado"));
    assert!(text(act(Action::Click { target: "5".into() })).contains("«¿seguro?»"));
    assert!(act(Action::Read { selector: None }).unwrap_err().contains("web-answer"));
    text(act(Action::Answer { accept: true }));
    assert!(text(act(Action::Eval { code: "document.querySelector('p').textContent".into() })).ends_with("true"));
    text(act(Action::Type { target: "select".into(), text: "azul".into(), enter: false }));
    assert!(text(act(Action::Eval { code: "Promise.resolve({ v: document.querySelector('select').value })".into() })).contains("\"v\": \"azul\""));
    assert!(act(Action::Click { target: "#no".into() }).unwrap_err().contains("nothing on the page"));
    assert!(act(Action::Eval { code: "no.existe".into() }).unwrap_err().contains("ReferenceError"));
    assert!(matches!(act(Action::Shot), Ok(Outcome::Picture(data)) if data.starts_with("/9j/")));

    let sent = text(act(Action::Type { target: "[name=n]".into(), text: "ñandú".into(), enter: true }));
    assert!(sent.contains("«Dos»") && sent.contains("/two?n=%C3%B1and%C3%BA"), "{sent}");
    assert!(text(act(Action::Go { step: -1 })).contains("«Uno»"));
    text(act(Action::Reload));
    assert!(act(Action::Click { target: "1".into() }).unwrap_err().contains("web-read again"), "numbers of the page before");
    text(act(Action::Read { selector: None }));
    assert!(text(act(Action::Click { target: "[6]".into() })).contains("«Dos»"), "a new window opens in the same page");
    assert!(pool.arrive(&profile, "http://127.0.0.1:1/", true).unwrap_err().contains("could not be loaded"));
    close(&pool, "p");
}
