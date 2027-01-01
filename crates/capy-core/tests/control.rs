use capy_core::control::{self, mcp, Kind, Parsed, Reply, Request};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("capy-control-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for file in ["a.rs", "b.rs:7"] {
            std::fs::write(dir.join(file), "x").unwrap();
        }
        Self(dir)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn parse(line: &str, cwd: &Path) -> Result<Parsed, String> {
    control::parse_args(&line.split(' ').map(String::from).collect::<Vec<_>>(), cwd, std::io::empty())
}

fn request(line: &str, cwd: &Path) -> Request {
    match parse(line, cwd) {
        Ok(Parsed::Send { request, .. }) => request,
        other => panic!("{line}: {other:?}"),
    }
}

#[test]
fn the_catalogue_is_consistent() {
    let commands = &control::catalog().commands;
    for (i, command) in commands.iter().enumerate() {
        assert!(commands[..i].iter().all(|other| other.name != command.name), "{} twice", command.name);
        assert!(!command.description.is_empty() && command.description.len() < 200, "{}", command.name);
        let positionals: Vec<_> = command.args.iter().filter(|a| a.positional).collect();
        assert!(positionals.iter().rev().skip(1).all(|a| !a.many), "{}: only the last can be a list", command.name);
        for arg in &command.args {
            assert!(!["space", "json", "help"].contains(&arg.name.as_str()), "{}: reserved {}", command.name, arg.name);
            assert!(!arg.positional || arg.kind != Kind::Boolean, "{}", command.name);
        }
        assert!(control::usage().contains(&format!("\n  {}", command.name)));
    }
}

#[test]
fn a_command_line_becomes_a_request() {
    let dir = Dir::new("parse");
    let file = dir.0.join("a.rs").display().to_string();
    let args = |line: &str| Value::Object(request(line, &dir.0).args);
    assert_eq!(args("open a.rs"), json!({ "path": file }));
    assert_eq!(args("open a.rs:20"), json!({ "path": file, "line": 20 }));
    assert_eq!(args("open sub/../a.rs:20:3 --preview"), json!({ "path": file, "line": 20, "column": 3, "preview": true }));
    assert_eq!(args("open --line=5 a.rs:20"), json!({ "path": file, "line": 5 }));
    assert_eq!(args("open b.rs:7"), json!({ "path": dir.0.join("b.rs:7") }), "a file with that very name wins");
    assert_eq!(request("status --space work", &dir.0).space.as_deref(), Some("work"));
    assert!(matches!(parse("status --json", &dir.0), Ok(Parsed::Send { json: true, .. })));
    assert!(matches!(parse("open --help", &dir.0), Ok(Parsed::Help(text)) if text.contains("[:line[:column] | :line-end]")));
    for wrong in ["fly", "open", "open a.rs extra", "open missing.rs", "open sub", "open a.rs:0", "open a.rs --line x", "open a.rs --line", "open a.rs --what", "status --path a"] {
        assert!(parse(wrong, &dir.0).is_err(), "{wrong}");
    }
}

#[test]
fn a_request_line_is_checked_again_by_the_window() {
    let dir = Dir::new("line");
    let good = request("open a.rs:2", &dir.0);
    assert_eq!(control::parse_request_line(&control::request_line(&good)), Ok(good));
    let refused = |request: Value| control::parse_request_line(&format!("ctl {request}\n")).unwrap_err();
    assert!(refused(json!({ "v": 2, "command": "status" })).contains("versions"));
    assert!(refused(json!({ "v": 1, "command": "fly" })).contains("unknown command"));
    assert!(refused(json!({ "v": 1, "command": "status", "session": 7 })).contains("invalid"));
    assert!(refused(json!({ "v": 1, "command": "open", "args": { "path": "a.rs" } })).contains("not a file"), "no folder to resolve it");
    assert!(refused(json!({ "v": 1, "command": "open", "args": { "path": "/a\nb" } })).contains("usable path"));
    assert!(refused(json!({ "v": 1, "command": "open", "args": { "path": dir.0.join("a.rs"), "line": 0 } })).contains("between"));
    assert!(refused(json!({ "v": 1, "command": "open", "args": { "path": dir.0.join("a.rs"), "x": 1 } })).contains("no argument x"));
    let long = "x".repeat(100_000);
    assert!(refused(json!({ "v": 1, "command": long.clone() })).len() < 200, "a reply never repeats a long name");
    assert!(refused(json!({ "v": 1, "command": "spaces", "args": { (long.clone()): 1 } })).len() < 200);
    assert!(control::parse_request_line(&format!("ctl {}\n", "x".repeat(control::MAX_REQUEST))).unwrap_err().contains("2048 KB"));
    assert!(control::parse_request_line("hello\n").is_err());
}

fn talk(lines: &[Value], cwd: &Path, reply: Reply) -> (Vec<Value>, Vec<Request>) {
    let input: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let (mut output, mut sent) = (Vec::new(), Vec::new());
    mcp::serve(input.as_bytes(), &mut output, cwd, |request| {
        sent.push(request.clone());
        reply.clone()
    })
    .unwrap();
    (String::from_utf8(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect(), sent)
}

fn call(id: i64, name: &str, arguments: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } })
}

#[test]
fn a_client_with_a_handshake_lists_and_calls_tools() {
    let dir = Dir::new("legacy");
    let reply = Reply { ok: true, message: "opened".into(), data: json!({ "tab": "t1" }) };
    let (answers, sent) = talk(
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {} } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": "two", "method": "tools/list" }),
            call(3, "open", json!({ "path": "a.rs", "line": 4, "space": "work" })),
            json!({ "jsonrpc": "2.0", "id": 4, "method": "ping" }),
            json!({ "jsonrpc": "2.0", "id": 5, "method": "initialize", "params": { "protocolVersion": "1999-01-01" } }),
        ],
        &dir.0,
        reply,
    );
    assert_eq!(answers.len(), 5, "a notification has no answer");
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(answers[1]["id"], "two");
    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), control::catalog().commands.len());
    let open = tools.iter().find(|t| t["name"] == "open").unwrap();
    assert_eq!(open["inputSchema"]["required"], json!(["path"]));
    assert_eq!(open["annotations"]["readOnlyHint"], false);
    assert_eq!(answers[2]["result"], json!({ "content": [{ "type": "text", "text": "opened" }], "isError": false, "structuredContent": { "tab": "t1" } }));
    let mut from_cli = request("open a.rs:4 --space work", &dir.0);
    from_cli.cwd = Some(dir.0.clone());
    assert_eq!(sent, [from_cli], "the console and MCP send the same request");
    assert_eq!(answers[3]["result"], json!({}));
    assert_eq!(answers[4]["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn a_client_without_a_handshake_is_served_too() {
    let meta = |version: &str| json!({ "io.modelcontextprotocol/protocolVersion": version, "io.modelcontextprotocol/clientCapabilities": {} });
    let ask = |id: i64, method: &str, version: &str| json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": { "_meta": meta(version) } });
    let reply = Reply::refused("");
    let (answers, _) = talk(&[ask(1, "server/discover", "2026-07-28"), ask(2, "tools/list", "2026-07-28"), ask(3, "tools/list", "1900-01-01")], Path::new("/"), reply);
    assert_eq!(answers[0]["result"]["supportedVersions"][0], "2026-07-28");
    assert_eq!(answers[0]["result"]["resultType"], "complete");
    assert_eq!(answers[1]["result"]["resultType"], "complete");
    assert!(answers[1]["result"]["ttlMs"].is_number() && answers[1]["result"]["cacheScope"].is_string());
    assert_eq!(answers[2]["error"]["code"], -32022);
    assert_eq!(answers[2]["error"]["data"]["requested"], "1900-01-01");
}

#[test]
fn mistakes_are_answered_and_the_server_goes_on() {
    let dir = Dir::new("wrong");
    let mut input = b"{broken\n[1]\n\n".to_vec();
    for message in [
        call(1, "fly", json!({})),
        call(2, "open", json!({ "path": "missing.rs" })),
        call(3, "open", json!([1])),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/list" }),
        json!({ "jsonrpc": "2.0", "id": 9, "result": {} }),
        call(5, "status", json!({})),
    ] {
        input.extend(format!("{message}\n").bytes());
    }
    let mut output = Vec::new();
    mcp::serve(&input[..], &mut output, &dir.0, |_| Reply::refused("capy is not running")).unwrap();
    let answers: Vec<Value> = String::from_utf8(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let codes: Vec<_> = answers.iter().map(|a| a["error"]["code"].as_i64()).collect();
    assert_eq!(codes, [Some(-32700), Some(-32600), Some(-32602), None, Some(-32602), Some(-32601), None]);
    assert_eq!(answers[3]["result"]["isError"], true, "the model can correct a wrong argument");
    assert_eq!(answers[6]["result"], json!({ "content": [{ "type": "text", "text": "capy is not running" }], "isError": true }));
}

#[test]
fn every_kind_of_argument_is_checked() {
    let dir = Dir::new("kinds");
    let args = |line: &str| Value::Object(request(line, &dir.0).args);
    assert_eq!(args("notify all tests pass"), json!({ "text": "all tests pass" }));
    assert_eq!(args("progress 60 running tests"), json!({ "value": "60", "text": "running tests" }));
    assert_eq!(args("compare main"), json!({ "base": "main" }));
    assert_eq!(args("mark a.rs gone.rs --color danger"), json!({ "paths": [dir.0.join("a.rs"), dir.0.join("gone.rs")], "color": "danger" }));
    assert_eq!(args("terminal --type=ls --cwd sub"), json!({ "type": "ls", "cwd": dir.0.join("sub") }));
    assert_eq!(args("open a.rs:20-35 --focus"), json!({ "path": dir.0.join("a.rs"), "line": 20, "end": 35, "focus": true }));
    assert_eq!(args("mark -- --odd"), json!({ "paths": [dir.0.join("--odd")] }));
    for wrong in ["mark", "mark a.rs --color pink", "terminal --cwd a.rs", "run", "terminal ls"] {
        assert!(parse(wrong, &dir.0).is_err(), "{wrong}");
    }

    let check = |name: &str, args: Value| control::validate(control::find(name).unwrap(), args.as_object().unwrap().clone(), &dir.0);
    for typed in ["ls\nrm -rf x", "ls\r", "\u{1b}[31mls", "ls\u{202e}", "ls\u{e0041}", "ls\u{200b}", "ls\u{200d}", "ls\u{200e}", "l\u{ad}s", "ls\u{3164}", "👩\u{200d}\u{200d}", "a\u{fe0f}", "❤\u{fe0f}\u{fe0f}", "ls\u{fffa}", "ls\u{1d175}", "ls\u{2028}rm", "", " "] {
        assert!(check("terminal", json!({ "type": typed })).is_err(), "{typed:?}");
    }
    // What Unicode says that is not drawn (`Default_Ignorable_Code_Point`).
    for range in [0xad..=0xad, 0x34f..=0x34f, 0x61c..=0x61c, 0x115f..=0x1160, 0x17b4..=0x17b5, 0x180b..=0x180f, 0x200b..=0x200f, 0x202a..=0x202e, 0x2060..=0x206f, 0x3164..=0x3164, 0xfe00..=0xfe0f, 0xfeff..=0xfeff, 0xffa0..=0xffa0, 0xfff0..=0xfff8, 0x1bca0..=0x1bca3, 0x1d173..=0x1d17a, 0xe0000..=0xe0fff] {
        for c in range.filter_map(char::from_u32) {
            assert!(check("terminal", json!({ "type": format!("a{c}b") })).is_err(), "{c:?}");
        }
    }
    assert_eq!(Value::Object(check("progress", json!({ "value": 50 })).unwrap()), json!({ "value": "50" }), "a number is fine as text");
    assert!(check("mark", json!({ "paths": "a.rs" })).is_err());
    assert!(check("mark", json!({ "paths": vec!["a"; 201] })).is_err());
    assert!(check("diff", json!({ "path": "a.rs", "staged": "yes" })).is_err());
}

#[test]
fn the_repository_is_the_one_around_the_file() {
    let dir = Dir::new("repo");
    std::fs::create_dir_all(dir.0.join("sub/.git")).unwrap();
    let repo = |line: &str| control::repo_of(&request(line, &dir.0));
    assert_eq!(repo("diff sub/deep/gone.rs"), Some(dir.0.join("sub")));
    assert_eq!(repo("compare main --repo sub"), Some(dir.0.join("sub")));
    assert_eq!(repo("diff a.rs"), None);
}

#[test]
fn connecting_shows_the_command_of_each_agent() {
    let show = |line: &str, capy: &str| control::connect::run(&line.split(' ').map(String::from).collect::<Vec<_>>(), Path::new(capy));
    for agent in capy_agents::catalog() {
        let shown = show(&format!("install {} --print", agent.id), "/opt/capy").unwrap();
        assert!(shown.starts_with(&format!("{} mcp add", agent.id)) && shown.ends_with("/opt/capy mcp"), "{shown}");
    }
    assert!(show("install claude --print", "/my apps/it's").unwrap().ends_with(r"'/my apps/it'\''s' mcp"));
    assert_eq!(show("uninstall codex --print", "/opt/capy").unwrap(), "codex mcp remove capy");
    assert!(show("uninstall opencode", "/opt/capy").unwrap_err().contains("no command"));
    for wrong in ["install", "install aider", "remove claude", "install claude codex"] {
        assert!(show(wrong, "/opt/capy").unwrap_err().contains("usage"), "{wrong}");
    }
}

#[test]
fn a_wrong_space_is_refused_instead_of_ignored() {
    let dir = Dir::new("space");
    let long = "x".repeat(300);
    for wrong in [" ", "a\nb", long.as_str()] {
        let words = ["open", "a.rs", "--space", wrong].map(String::from);
        assert!(control::parse_args(&words, &dir.0, std::io::empty()).is_err(), "{wrong:?}");
        let line = json!({ "v": control::CONTROL_PROTOCOL, "command": "status", "args": {}, "space": wrong });
        assert!(control::parse_request_line(&format!("ctl {line}")).is_err(), "{wrong:?}");
    }
    let calls: String = [json!(42), json!(" "), json!(null)]
        .iter()
        .map(|space| format!("{}\n", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "status", "arguments": { "space": space } } })))
        .collect();
    let (mut out, mut sent) = (Vec::new(), 0);
    control::mcp::serve(calls.as_bytes(), &mut out, &dir.0, |_| {
        sent += 1;
        control::Reply { ok: true, message: "ok".into(), data: Value::Null }
    })
    .unwrap();
    let errors: Vec<bool> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["result"]["isError"] == true).collect();
    assert_eq!((errors, sent), (vec![true, true, false], 1));
}

#[test]
fn a_note_keeps_its_lines_and_never_takes_a_path() {
    let request = |args: serde_json::Value| control::parse_request_line(&format!("ctl {}\n", json!({ "v": 1, "command": "note", "cwd": "/", "args": args })));
    let text = "# A\n\n```mermaid\nflowchart LR\n\ta --> b\n```";
    assert_eq!(request(json!({ "title": "A", "text": text })).unwrap().args["text"], text);
    assert!(request(json!({ "title": "A", "text": "a\u{1b}[31m" })).is_err());
    assert!(request(json!({ "title": "A", "text": " \n" })).is_err());
    assert!(request(json!({ "title": "A", "text": text, "path": "/etc/a.carpi" })).is_err());
}

#[test]
fn a_picture_is_an_image_for_mcp_and_a_file_for_the_console() {
    let shot = || Reply { ok: true, message: String::new(), data: json!({ "image": "/9j/" }) };
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "web-shot", "arguments": {} } });
    let mut output = Vec::new();
    mcp::serve(format!("{call}\n").as_bytes(), &mut output, Path::new("/"), |_| shot()).unwrap();
    let answer: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(answer["result"]["content"], json!([{ "type": "image", "data": "/9j/", "mimeType": "image/jpeg" }]));
    let path = control::save_picture(&shot()).unwrap().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), [0xff, 0xd8, 0xff]);
    std::fs::remove_file(path).unwrap();
    assert!(control::save_picture(&Reply::refused("no")).is_none());
}

fn ask(args: &[&str], input: &str) -> Result<serde_json::Map<String, Value>, String> {
    sent_by(&[&["ask"], args].concat(), input)
}

/// The arguments of a command line once the window has checked them.
fn sent_by(args: &[&str], input: &str) -> Result<serde_json::Map<String, Value>, String> {
    let args: Vec<String> = args.iter().map(|word| word.to_string()).collect();
    match control::parse_args(&args, Path::new("/"), input.as_bytes())? {
        Parsed::Send { request, .. } => Ok(control::parse_request_line(&control::request_line(&request))?.args),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_option_that_is_a_list_can_be_repeated() {
    let args = ask(&["Which", "database?", "--options", "Postgres", "--options=SQLite", "--focus"], "").unwrap();
    assert_eq!(Value::Object(args), json!({ "question": "Which database?", "options": ["Postgres", "SQLite"], "focus": true }));
    let options = |count: usize| ask(&std::iter::once("Q").chain(["--options", "a"].into_iter().cycle().take(count * 2)).collect::<Vec<_>>(), "");
    assert!(options(8).is_ok());
    assert!(options(9).unwrap_err().contains("1 to 8"));
    assert!(ask(&["Q", "--options", &"é".repeat(201)], "").is_err());
}

#[test]
fn a_dash_reads_text_of_several_lines_from_the_standard_input() {
    assert_eq!(ask(&["Q", "--text", "-"], "# A\n\nb\n").unwrap()["text"], "# A\n\nb");
    assert_eq!(ask(&["Q", "--text", "-"], "# A\r\n\r\nb\r\n").unwrap()["text"], "# A\n\nb");
    assert_eq!(ask(&["-"], "ignored").unwrap()["question"], "-", "only where several lines fit");
    assert!(ask(&["Q", "--text", "-"], " ").is_err());
    assert!(control::parse_args(&["ask", "Q", "--text", "-"].map(String::from), Path::new("/"), &b"\xff"[..]).unwrap_err().contains("UTF-8"));
}

#[test]
fn a_limit_in_bytes_counts_bytes_and_its_text_always_fits_in_a_request() {
    let limit = 60_000;
    for text in ["é".repeat(limit / 2), "\"".repeat(limit), "\n\\".repeat(limit / 2 - 1) + "aa"] {
        assert_eq!(text.len(), limit);
        assert_eq!(ask(&["Q", "--text", "-"], &text).unwrap()["text"], text.as_str());
        assert!(ask(&["Q", "--text", "-"], &format!("{text}a")).unwrap_err().contains("60000 bytes"));
    }
}

#[test]
fn a_board_has_room_for_its_live_part_and_no_more() {
    let board = |html: &str| control::parse_args(&["board", "T", "--html", "-"].map(String::from), Path::new("/"), html.as_bytes());
    for text in ["é".repeat(250_000), "\"".repeat(500_000)] {
        let Ok(Parsed::Send { request, .. }) = board(&text) else { panic!("it fits") };
        assert_eq!(request.args["html"], text.as_str());
        assert!(control::parse_request_line(&control::request_line(&request)).is_ok(), "also as a request");
        assert!(board(&format!("{text}a")).unwrap_err().contains("500000 bytes"));
    }
}

#[test]
fn an_answer_is_one_paste_without_control_characters() {
    assert_eq!(control::paste_of("a\u{e0041}b\u{200b}c 👩‍💻❤️"), "\x1b[200~abc 👩‍💻❤️\x1b[201~", "nothing the user did not see");
    assert_eq!(control::paste_of("a\u{200d}b\u{200c}c\u{200e}می\u{200c}خواهم"), "\x1b[200~abcمی\u{200c}خواهم\x1b[201~", "joiners only where a script uses them");
    assert_eq!(control::paste_of("1️⃣ ❤️‍🔥 👩‍💻"), "\x1b[200~1️⃣ ❤️‍🔥 👩‍💻\x1b[201~");
    assert_eq!(control::paste_of("a\u{202e}b\u{2066}c\u{2028}d"), "\x1b[200~abcd\x1b[201~", "nothing that changes the order the user saw");
    assert_eq!(control::paste_of("a\r\nb\tc"), "\x1b[200~a\rb\tc\x1b[201~");
    assert_eq!(control::paste_of("a\x1b[201~\rrm -rf\x03\u{9b}201~"), "\x1b[200~a[201~rm -rf201~\x1b[201~");
}

#[test]
fn the_memory_is_only_about_the_space_of_the_terminal() {
    let dir = Dir::new("memory");
    for line in ["memory", "memory api", "tasks", "task Write the tests --state doing", "remember api --text x --version 1f --add", "decide Use Postgres --text x", "connect backend --topics api --topics ui", "peers", "tell codex --text x", "tell --topic api --text x", "tell user --files a.rs --text x", "tell --global --text x", "messages --all", "listen --once --seconds 5"] {
        assert!(parse(line, &dir.0).is_ok(), "{line}");
        assert!(parse(&format!("{line} --space other"), &dir.0).unwrap_err().contains("takes no space"), "{line}");
        let sent = Request { space: Some("other".into()), ..request(line, &dir.0) };
        assert!(control::parse_request_line(&control::request_line(&sent)).unwrap_err().contains("takes no space"), "{line}");
    }
    let (answers, sent) = talk(&[call(1, "memory", json!({ "space": "other" })), call(2, "memory", json!({ "topic": "api" }))], &dir.0, Reply { ok: true, message: "x".into(), data: Value::Null });
    assert_eq!((answers[0]["result"]["isError"].as_bool(), sent.len()), (Some(true), 1));
    let has_space = |name: &str| control::schema(control::find(name).unwrap())["properties"].get("space").is_some();
    assert!(!has_space("memory") && has_space("report"));
    let help = |line: &str| match parse(line, &dir.0) {
        Ok(Parsed::Help(text)) => text,
        other => panic!("{other:?}"),
    };
    assert!(!help("memory --help").contains("--space") && help("report --help").contains("--space"));
    let listed: Vec<_> = control::catalog().commands.iter().filter(|c| c.own_space).map(|c| c.name.as_str()).collect();
    assert_eq!(listed, capy_core::space_memory::COMMANDS);
    let long = |bytes: usize| sent_by(&["decide", "x", "--text", "-"], &"x".repeat(bytes));
    assert!(long(10_000).is_ok() && long(10_001).is_err());
    assert!(sent_by(&["decide", &"x".repeat(201), "--text", "x"], "").is_err() && sent_by(&["task", &"x".repeat(301)], "").is_err());
}

#[test]
fn the_as_option_sets_the_guest_without_touching_the_text() {
    let dir = Dir::new("as-option");
    for line in ["tell boss --text hi --as abc", "tell boss --text hi --as=abc"] {
        let parsed = request(line, &dir.0);
        assert_eq!(parsed.guest.as_deref(), Some("abc"), "{line}");
        assert_eq!(parsed.args["text"], "hi", "{line}");
        assert_eq!(parsed.args["to"], "boss", "{line}");
    }
}

#[test]
fn the_invite_variable_joins_a_tell_as_a_guest() {
    let dir = Dir::new("invite-variable");
    let req = request("tell boss --text hi", &dir.0);
    assert_eq!(req.guest, None);
    let joined = control::with_invite(req, Some("env".into()));
    assert_eq!(joined.guest.as_deref(), Some("env"));
    assert_eq!(joined.args["text"], "hi");
}

#[test]
fn the_as_option_wins_over_the_invite_variable() {
    let dir = Dir::new("as-wins");
    let req = request("tell boss --text hi --as abc", &dir.0);
    assert_eq!(req.guest.as_deref(), Some("abc"));
    assert_eq!(control::with_invite(req, Some("env".into())).guest.as_deref(), Some("abc"));
}

#[test]
fn the_invite_variable_is_ignored_by_other_commands() {
    let dir = Dir::new("invite-other");
    for line in ["open a.rs", "report working x", "invite a"] {
        let req = request(line, &dir.0);
        assert_eq!(req.guest, None, "{line}");
        assert_eq!(control::with_invite(req, Some("env".into())).guest, None, "{line}");
    }
}

#[test]
fn a_blank_invite_variable_gives_no_guest() {
    let dir = Dir::new("invite-blank");
    let tell = || request("tell boss --text hi", &dir.0);
    assert_eq!(control::with_invite(tell(), Some("env".into())).guest.as_deref(), Some("env"), "a real code is used");
    for blank in ["", "   "] {
        assert_eq!(control::with_invite(tell(), Some(blank.into())).guest, None, "{blank:?}");
    }
}

#[test]
fn the_as_option_is_refused_in_other_commands() {
    let dir = Dir::new("as-refused");
    for (name, line, arguments) in [
        ("open", "open a.rs --as abc", json!({ "path": dir.0.join("a.rs") })),
        ("report", "report working x --as abc", json!({ "state": "working", "text": "x" })),
        ("invite", "invite a --as abc", json!({ "name": "a" })),
    ] {
        let refused = control::parse_args(&line.split(' ').map(String::from).collect::<Vec<_>>(), &dir.0, std::io::empty());
        let err = refused.expect_err(line);
        let first = err.lines().next().unwrap_or_default();
        assert!(first.contains(name), "{line}: {err}");
        assert!(!first.contains("unknown command") && !first.contains("unknown option"), "{line}: {err}");
        let raw = json!({ "v": control::CONTROL_PROTOCOL, "command": name, "args": arguments, "cwd": dir.0, "guest": "abc" });
        let err = control::parse_request_line(&format!("ctl {raw}\n")).expect_err(&format!("{name} refuses a guest"));
        let first = err.lines().next().unwrap_or_default();
        assert!(first.contains(name), "{name}: {err}");
    }
}

#[test]
fn a_bad_guest_code_is_refused() {
    let dir = Dir::new("as-bad");
    let long = "x".repeat(300);
    let bad = [String::new(), long, "a\u{1b}b".into()];
    for code in &bad {
        let args = ["tell", "boss", "--text", "hi", "--as", code];
        assert!(control::parse_args(&args.map(String::from), &dir.0, std::io::empty()).is_err(), "--as {code:?}");
        let inline = format!("--as={code}");
        let args = ["tell", "boss", "--text", "hi", inline.as_str()];
        assert!(control::parse_args(&args.map(String::from), &dir.0, std::io::empty()).is_err(), "{inline:?}");
        let line = json!({ "v": control::CONTROL_PROTOCOL, "command": "tell", "guest": code, "cwd": dir.0, "args": { "text": "hi" } });
        assert!(control::parse_request_line(&format!("ctl {line}\n")).is_err(), "line with {code:?}");
    }
}

#[test]
fn a_request_line_keeps_the_guest_and_a_plain_one_does_not_name_it() {
    let dir = Dir::new("kept-line");
    let with = request("tell boss --text hi --as abc", &dir.0);
    let line = control::request_line(&with);
    assert!(line.contains("\"guest\":\"abc\""), "{line}");
    let back = control::parse_request_line(&line).unwrap();
    assert_eq!(back.guest.as_deref(), Some("abc"));
    assert_eq!(back, with);
    let plain = request("tell boss --text hi", &dir.0);
    let plain_line = control::request_line(&plain);
    assert!(!plain_line.contains("guest"), "{plain_line}");
    let back = control::parse_request_line(&plain_line).unwrap();
    assert_eq!(back.guest, None);
    assert_eq!(back, plain);
}

#[test]
fn an_old_request_line_without_a_guest_is_still_read() {
    let line = json!({ "v": control::CONTROL_PROTOCOL, "command": "status" });
    let request = control::parse_request_line(&format!("ctl {line}\n")).unwrap();
    assert_eq!(request.command, "status");
    assert_eq!(request.guest, None);
}

#[test]
fn the_catalogue_has_the_invite_command() {
    let invite = control::find("invite").expect("invite command");
    assert!(invite.own_space);
    assert_eq!(invite.args.len(), 3);
    let arg = |name: &str| invite.args.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("invite has no {name}"));
    let name = arg("name");
    assert!(name.positional && name.required);
    let topics = arg("topics");
    assert!(topics.many && !topics.positional);
    let end = arg("end");
    assert_eq!(end.kind, Kind::Boolean);
    assert!(!end.positional);
}

#[test]
fn mcp_tools_take_as_only_where_it_is_allowed_and_send_it_as_the_guest() {
    let dir = Dir::new("mcp-guest");
    let reply = Reply { ok: true, message: "sent".into(), data: Value::Null };
    let (answers, sent) = talk(
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
            call(2, "tell", json!({ "to": "boss", "text": "hi", "as": "abc" })),
        ],
        &dir.0,
        reply,
    );
    let tools = answers[0]["result"]["tools"].as_array().unwrap();
    let has_as = |name: &str| {
        let tool = tools.iter().find(|t| t["name"] == name).unwrap_or_else(|| panic!("no tool {name}"));
        tool["inputSchema"]["properties"].get("as").is_some()
    };
    for name in ["tell", "memory", "listen"] {
        assert!(has_as(name), "{name} takes as");
    }
    for name in ["open", "report", "invite"] {
        assert!(!has_as(name), "{name} does not take as");
    }
    assert_eq!(sent.len(), 1, "the call is sent");
    assert_eq!(sent[0].guest.as_deref(), Some("abc"));
    assert!(sent[0].args.get("as").is_none(), "as is not a normal argument");
    assert_eq!(sent[0].args["text"], "hi");
    assert_eq!(sent[0].args["to"], "boss");
    assert_eq!(answers[1]["result"]["isError"], false);
}

#[test]
fn mcp_tools_refuse_as_where_it_is_not_allowed_and_send_nothing() {
    let dir = Dir::new("mcp-as-refused");
    let reply = Reply { ok: true, message: "sent".into(), data: Value::Null };
    let (answers, sent) = talk(
        &[
            call(1, "open", json!({ "path": "a.rs", "as": "abc" })),
            call(2, "invite", json!({ "name": "a", "as": "abc" })),
        ],
        &dir.0,
        reply,
    );
    assert_eq!(answers.len(), 2);
    for answer in &answers {
        assert_eq!(answer["result"]["isError"], true, "{answer}");
        assert!(answer["result"]["content"][0]["text"].as_str().unwrap().contains("does not take --as"), "{answer}");
    }
    assert!(sent.is_empty(), "{sent:?}");
}
