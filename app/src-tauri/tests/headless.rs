//! `capy ui` and `capy mcp` with a real `capyd` and no window (D83). Needs `cargo build -p capyd`.

use capy_core::space_state::SpaceStore;
use capy_proto::{read_msg, write_msg, ClientMsg, DaemonMsg, SessionInfo, SpawnSpec, PROTOCOL_VERSION};
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const CAPY: &str = env!("CARGO_BIN_EXE_capy");

struct Machine {
    dir: PathBuf,
    capyd: Child,
    out: UnixStream,
    input: BufReader<UnixStream>,
}

impl Drop for Machine {
    fn drop(&mut self) {
        // SAFETY: it is our own child, not waited for yet. It ends its terminals first.
        unsafe { libc::kill(self.capyd.id() as i32, libc::SIGTERM) };
        let _ = self.capyd.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn wait_for<T>(mut look: impl FnMut() -> Option<T>, what: &str) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl Machine {
    fn start(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("capy-headless-{name}-{}", std::process::id()));
        for folder in ["run/capy", "state", "home"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::set_permissions(dir.join("run"), PermissionsExt::from_mode(0o700)).unwrap();
        let socket = dir.join("run/capy/capyd.sock");
        let mut command = Command::new(Path::new(CAPY).with_file_name("capyd"));
        command.args(["--idle-exit-secs", "60"]).stderr(Stdio::null());
        let capyd = with_folders(&mut command, &dir).spawn().expect("run cargo build -p capyd first");
        let out = wait_for(|| UnixStream::connect(&socket).ok(), "capyd");
        let input = BufReader::new(out.try_clone().unwrap());
        let mut machine = Self { dir, capyd, out, input };
        machine.ask(ClientMsg::Hello { version: PROTOCOL_VERSION, client: "test".into() }, |answer| matches!(answer, DaemonMsg::Welcome { .. }).then_some(()));
        machine
    }

    fn ask<T>(&mut self, message: ClientMsg, pick: impl Fn(DaemonMsg) -> Option<T>) -> T {
        write_msg(&mut self.out, &message).unwrap();
        loop {
            if let Some(found) = pick(read_msg(&mut self.input).unwrap()) {
                return found;
            }
        }
    }

    /// A terminal that runs each script left for it.
    fn terminal(&mut self, name: &str) -> SessionInfo {
        let folder = self.dir.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let script = r#"while :; do for s in *.sh; do [ -f "$s" ] || continue; mv "$s" "$s.run"; (sh "$s.run" > "$s.part" 2>&1; echo "exit $?" >> "$s.part"; mv "$s.part" "$s.out") & done; sleep 0.05; done"#;
        let spec = SpawnSpec { cwd: Some(folder), argv: vec!["sh".into(), "-c".into(), script.into()], env: vec![], cols: 80, rows: 24 };
        self.ask(ClientMsg::Spawn { req: 1, spec }, |answer| if let DaemonMsg::Spawned { info, .. } = answer { Some(info) } else { None })
    }

    fn save_space(&self, id: &str, terminals: &[&SessionInfo]) {
        let panel = |info: &&SessionInfo| json!({ "kind": "terminal", "state": { "sessionId": info.id } });
        let space = json!({ "id": id, "name": format!("Space {id}"), "cwd": "/w", "tabs": [{ "tree": { "children": terminals.iter().map(panel).collect::<Vec<_>>() } }] });
        let store = SpaceStore::new(self.dir.join("state/capy/spaces"));
        let rev = store.load(id).unwrap().map_or(0, |stored| stored.rev);
        store.save(id, rev, space.to_string()).unwrap();
    }

    fn begin(&self, terminal: &str, run: &str, commands: &str) {
        let folder = self.dir.join(terminal);
        std::fs::write(folder.join(run), commands.replace("capy ", &format!("'{CAPY}' "))).unwrap();
        std::fs::rename(folder.join(run), folder.join(format!("{run}.sh"))).unwrap();
    }

    fn end(&self, terminal: &str, run: &str) -> String {
        let out = self.dir.join(terminal).join(format!("{run}.sh.out"));
        wait_for(|| std::fs::read_to_string(&out).ok(), run)
    }

    fn run(&self, terminal: &str, run: &str, commands: &str) -> String {
        self.begin(terminal, run, commands);
        self.end(terminal, run)
    }
}

fn with_folders<'a>(command: &'a mut Command, dir: &Path) -> &'a mut Command {
    command.env("XDG_RUNTIME_DIR", dir.join("run")).env("XDG_STATE_HOME", dir.join("state")).env("XDG_CONFIG_HOME", dir.join("home")).env("HOME", dir.join("home")).env_remove("CAPY_INVITE").env_remove("CAPY_SESSION_ID").env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY")
}

#[test]
fn the_memory_and_the_bus_work_without_a_window() {
    let mut machine = Machine::start("bus");
    let (a, b, c) = (machine.terminal("a"), machine.terminal("b"), machine.terminal("c"));
    machine.save_space("one", &[&a, &b]);
    machine.save_space("two", &[&c]);

    let out = machine.run("a", "save", "capy ui connect backend --topics api && capy ui remember api --text 'Uses JSON' && capy ui decide Postgres --text why && capy ui task 'Test it' && capy ui memory api && capy ui tasks");
    assert!(out.contains("Uses JSON") && out.contains("T1") && out.ends_with("exit 0\n"), "{out}");
    let out = machine.run("b", "see", "capy ui connect tests --topics api; capy ui peers; capy ui tell backend --text hello; capy ui memory api");
    assert!(out.contains("backend") && out.contains("Uses JSON") && out.ends_with("exit 0\n"), "{out}");
    let out = machine.run("a", "hear", "capy ui messages; capy ui tell tests --reply-to 1 --text hi");
    assert!(out.contains("hello") && out.ends_with("exit 0\n"), "{out}");
    let out = machine.run("c", "far", "capy ui memory api; capy ui messages");
    assert!(!out.contains("Uses JSON") && !out.contains("hello"), "another Space: {out}");

    std::fs::write(machine.dir.join("a/menu.png"), "a picture").unwrap();
    let out = machine.run("a", "attach", "capy ui remember api --add --text 'See ![Our menu](menu.png)' --files menu.png --files plan.txt; echo plan > plan.txt; capy ui remember api --add --text Plan --files plan.txt && capy ui memory api");
    assert!(out.contains("plan.txt: No such file") && out.contains("Uses JSON") && out.contains("](assets/plan.txt.svg)") && out.ends_with("exit 0\n"), "{out}");
    assert!(!out.contains("Our menu"), "nothing of a write without all its files: {out}");
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "remember", "arguments": { "topic": "api", "text": "See ![Our menu](menu.png)", "add": true, "files": [machine.dir.join("a/menu.png")] } } });
    let out = machine.run("a", "attach-mcp", &format!("printf '%s\\n' '{call}' | capy mcp; capy ui memory api"));
    assert!(out.contains("![Our menu](assets/menu.png)"), "{out}");

    std::fs::write(machine.dir.join("secret"), "x").unwrap();
    let out = machine.run("a", "attach-secret", &format!("printf '%s\\n' '{}' | capy mcp", call.to_string().replace("a/menu.png", "secret")));
    assert!(out.contains("only takes files from there"), "{out}");

    let call = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"memory","arguments":{"topic":"api"}}}"#;
    let out = machine.run("b", "mcp", &format!("printf '%s\\n' '{call}' | capy mcp"));
    assert!(out.contains("Uses JSON"), "{out}");
    let page = std::fs::read_to_string(machine.dir.join("state/capy/space-memory/one/README.md")).unwrap();
    assert_eq!(page, "# Space one\n", "the window has the texts of the page");
}

#[test]
fn who_is_unknown_is_refused_and_an_invitation_works() {
    let mut machine = Machine::start("who");
    let (a, _lost) = (machine.terminal("a"), machine.terminal("lost"));
    machine.save_space("one", &[&a]);
    let out = machine.run("lost", "try", "capy ui memory");
    assert!(out.contains("its saved Spaces do not tell which one") && out.ends_with("exit 1\n"), "{out}");
    let out = machine.run("a", "other", "capy ui memory --space two");
    assert!(out.contains("takes no space") && out.ends_with("exit 2\n"), "{out}");

    let outside = |arguments: &[&str]| {
        let mut command = Command::new(CAPY);
        command.arg("ui").args(arguments).env("CAPY_SESSION_ID", a.id.to_string());
        let out = with_folders(&mut command, &machine.dir).env("CAPY_SESSION_ID", a.id.to_string()).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
    };
    let (code, said) = outside(&["tell", "--text", "x"]);
    assert!(code == Some(1) && said.contains("run this from that terminal"), "its variable is no proof: {said}");
    let out = machine.run("a", "invite", "capy ui connect boss > /dev/null; capy ui invite tester --json");
    let invited: serde_json::Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
    let code = invited["data"]["code"].as_str().unwrap_or_else(|| panic!("{invited}"));
    let (exit, said) = outside(&["tell", "boss", "--text", "from outside", "--as", code]);
    assert_eq!(exit, Some(0), "{said}");
    assert!(machine.run("a", "hear", "capy ui messages").contains("from outside"));
}

#[test]
fn a_listen_hears_each_message_once_and_says_how_long_it_waited() {
    let mut machine = Machine::start("listen");
    let (a, b) = (machine.terminal("a"), machine.terminal("b"));
    machine.save_space("one", &[&a, &b]);
    machine.run("a", "join", "capy ui connect ears");
    assert!(machine.run("a", "quiet", "capy ui listen --once --seconds 2").contains("Nothing new in 2 seconds"));
    machine.begin("a", "listen", "capy ui listen > heard & while [ ! -f stop ]; do sleep 0.05; done; kill $!; cat heard");
    for n in 1..=4 {
        machine.run("b", &format!("tell{n}"), &format!("capy ui tell ears --text 'number {n}.'"));
    }
    let heard = machine.dir.join("a/heard");
    wait_for(|| std::fs::read_to_string(&heard).ok().filter(|text| text.contains("number 4.")), "the last message");
    std::fs::write(machine.dir.join("a/stop"), "").unwrap();
    let out = machine.end("a", "listen");
    for n in 1..=4 {
        assert_eq!(out.matches(&format!("number {n}.")).count(), 1, "{out}");
    }
}

#[test]
fn what_needs_the_window_or_a_folder_says_so_at_once() {
    let mut machine = Machine::start("refused");
    let a = machine.terminal("a");
    machine.save_space("one", &[&a]);
    std::fs::write(machine.dir.join("a/x.rs"), "").unwrap();
    let start = Instant::now();
    for command in ["open x.rs", "ask 'Which?'", "board x --text y", "report working x", "status"] {
        let name = command.split(' ').next().unwrap();
        let out = machine.run("a", name, &format!("capy ui {command}"));
        assert!(out.contains(&format!("{name} needs its window")) && out.ends_with("exit 1\n"), "{out}");
    }
    assert!(start.elapsed() < Duration::from_secs(15), "none waited for an answer");

    // SAFETY: it only reads the identity of this process. Root may write everywhere.
    if unsafe { libc::getuid() } != 0 {
        let folder = machine.dir.join("state/capy/space-memory/one/memory");
        machine.run("a", "first", "capy ui remember api --text x");
        std::fs::set_permissions(&folder, PermissionsExt::from_mode(0o500)).unwrap();
        let out = machine.run("a", "denied", "capy ui remember other --text x");
        std::fs::set_permissions(&folder, PermissionsExt::from_mode(0o700)).unwrap();
        assert!(out.contains("Permission denied") && out.contains("sandbox") && out.ends_with("exit 1\n"), "{out}");
    }
}

#[test]
fn a_window_that_loads_or_goes_away_loses_nothing() {
    let mut machine = Machine::start("window");
    let (a, b) = (machine.terminal("a"), machine.terminal("b"));
    machine.save_space("one", &[&a, &b]);
    machine.run("a", "join", "capy ui connect ears");
    let window = UnixListener::bind(machine.dir.join("run/capy/ui.sock")).unwrap();
    let take = || {
        let (mut stream, _) = window.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&mut stream).read_line(&mut line).unwrap();
        (stream, line)
    };

    machine.begin("b", "loading", "capy ui tell ears --text early");
    let (mut stream, line) = take();
    assert!(line.contains("early"));
    writeln!(stream, "{}", json!({ "ok": false, "message": "capy did not answer", "data": null })).unwrap();
    drop(stream);
    assert!(machine.end("b", "loading").ends_with("exit 0\n"), "it did nothing with it");

    machine.begin("b", "cut", "capy ui tell ears --text twice");
    drop(take());
    assert!(machine.end("b", "cut").contains("it may still send it"), "a write is not repeated");

    machine.begin("a", "listen", "capy ui listen --once --seconds 30");
    drop(take());
    drop(window);
    let out = machine.end("a", "listen");
    assert!(out.contains("early") && !out.contains("twice") && out.ends_with("exit 0\n"), "{out}");
}

#[test]
fn without_a_daemon_it_says_that_capy_is_not_running_and_does_not_start_it() {
    let dir = std::env::temp_dir().join(format!("capy-headless-none-{}", std::process::id()));
    let out = with_folders(Command::new(CAPY).args(["ui", "memory"]), &dir).output().unwrap();
    assert!(out.status.code() == Some(1) && String::from_utf8_lossy(&out.stderr).contains("capy is not running"));
    assert!(!dir.exists());
}
