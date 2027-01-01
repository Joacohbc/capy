//! The orchestrator of a Space (S9, D78): chosen in the chat, told by the agents, and who listens.

use capy_core::space_memory::{guest_of, Author, BusTarget, Lounge, Memory, Near, Open, Space, Texts, GONE};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("capy-chat-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn memory(&self, id: &str) -> Memory {
        Memory::new(&self.0.join("memories"), space(id, "Work"), texts()).unwrap()
    }
    fn lounge(&self) -> Lounge {
        Lounge::new(&self.0.join("memories"))
    }
    fn bus_file(&self) -> PathBuf {
        self.0.join("agent-bus/.bus.messages.json")
    }
    fn signal(&self) -> (u64, SystemTime) {
        let meta = fs::symlink_metadata(self.0.join("agent-bus/.bus.changed")).unwrap();
        (meta.ino(), meta.modified().unwrap())
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn space(id: &str, name: &str) -> Space {
    Space { id: id.into(), name: name.into(), folder: "/w".into() }
}

fn texts() -> Texts {
    let t = |s: &str| s.to_string();
    Texts {
        title: t("Memory of «Work»"),
        generated: t("Made by capy"),
        edit: t("Press edit"),
        instructions: t("Your instructions"),
        topics: t("Topics"),
        none: t("None yet"),
        decisions: t("Decisions: {n}"),
        tasks: t("Tasks to do: {n}"),
        sessions: t("Conversations: {n}"),
        config: t("Data"),
        more: t("and {n} more"),
        broken: t("{file} is broken"),
        place: t("In {folder}"),
    }
}

fn agent(name: &str, terminal: u64) -> Author {
    Author { agent: Some(name.into()), conversation: None, guest: None, code: None, terminal, started: 5 }
}

fn near() -> Vec<Near> {
    [("claude", 1), ("codex", 2), ("agy", 3), ("far", 4)].map(|(agent, terminal)| Near { agent: agent.into(), terminal }).into()
}

const OPEN: [Open; 4] = [(1, 5), (2, 5), (3, 5), (4, 5)];

fn chat(lounge: &Lounge, open: &[Open]) -> Value {
    serde_json::to_value(lounge.chat(open).unwrap()).unwrap()
}

fn orchestrators(chat: &Value) -> &serde_json::Map<String, Value> {
    chat["orchestrators"].as_object().expect("chat has orchestrators")
}

fn listening(chat: &Value) -> &serde_json::Map<String, Value> {
    chat["listening"].as_object().expect("chat has listening")
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn hear(memory: &Memory, who: &Author) -> Vec<String> {
    let reply = memory.messages(false, who).unwrap();
    reply.data["messages"].as_array().unwrap().iter().map(|one| one["text"].as_str().unwrap().to_string()).collect()
}

fn wait_listening(lounge: &Lounge, open: &[Open], key: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let now = chat(lounge, open);
        if now["listening"].get(key).is_some() {
            return now;
        }
        assert!(Instant::now() < deadline, "listening never showed {key}: {now}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_orchestrator_is_chosen_changed_removed_and_kept_across_spaces() {
    let dir = Dir::new();
    let (one, two) = (dir.lounge(), dir.lounge());
    one.lead("w1", Some((1, 5)), &OPEN).unwrap();
    // Another Lounge over the same folder sees it, and the wire says terminal:started.
    assert_eq!(orchestrators(&chat(&two, &OPEN)).get("w1"), Some(&json!("1:5")));
    one.lead("w1", Some((2, 5)), &OPEN).unwrap();
    assert_eq!(orchestrators(&chat(&two, &OPEN)).get("w1"), Some(&json!("2:5")));
    // Two Spaces have theirs and changing one does not move the other.
    one.lead("w2", Some((3, 5)), &OPEN).unwrap();
    assert_eq!((orchestrators(&chat(&two, &OPEN)).get("w1"), orchestrators(&chat(&two, &OPEN)).get("w2")), (Some(&json!("2:5")), Some(&json!("3:5"))));
    one.lead("w1", None, &OPEN).unwrap();
    let now = chat(&two, &OPEN);
    assert_eq!(orchestrators(&now).get("w1"), None);
    assert_eq!(orchestrators(&now).get("w2"), Some(&json!("3:5")));
}

#[test]
fn a_closed_terminal_is_not_the_orchestrator_nor_another_with_its_number() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    assert_eq!(orchestrators(&chat(&lounge, &[(2, 5)])).get("w1"), None, "its terminal closed");
    assert_eq!(orchestrators(&chat(&lounge, &[(1, 6)])).get("w1"), None, "another terminal got its number");
    assert_eq!(orchestrators(&chat(&lounge, &[(2, 5), (1, 6)])).get("w1"), None);
}

#[test]
fn an_orchestrator_that_is_not_open_is_refused_and_an_old_file_loads() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    assert_eq!(lounge.lead("w1", Some((1, 6)), &OPEN).unwrap_err(), GONE, "another start");
    assert_eq!(lounge.lead("w1", Some((9, 5)), &OPEN).unwrap_err(), GONE, "not open");
    assert_eq!(orchestrators(&chat(&lounge, &OPEN)).get("w1"), None);

    // A messages.json of before has no orchestrators nor listening, and still loads.
    fs::create_dir_all(dir.0.join("agent-bus")).unwrap();
    fs::write(dir.bus_file(), r#"{"last":0,"messages":[],"heard":{},"seen":{}}"#).unwrap();
    let old = chat(&lounge, &OPEN);
    assert_eq!(orchestrators(&old).len(), 0);
    assert_eq!(listening(&old).len(), 0);
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    assert_eq!(orchestrators(&chat(&lounge, &OPEN)).get("w1"), Some(&json!("1:5")));
}

#[test]
fn tell_orchestrator_reaches_only_the_one_of_its_space_even_if_not_connected() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let (claude, codex, agy, far) = (agent("claude", 1), agent("codex", 2), agent("agy", 3), agent("far", 4));
    let one = dir.memory("w1");
    let other = dir.memory("w2");
    one.connect("backend", &[], &claude, &OPEN).unwrap();
    one.connect("worker", &[], &codex, &OPEN).unwrap();
    other.connect("front", &[], &agy, &OPEN).unwrap();
    other.connect("far", &[], &far, &OPEN).unwrap();
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    lounge.lead("w2", Some((3, 5)), &OPEN).unwrap();

    one.tell(BusTarget::One("orchestrator"), "for w1", &[], &near(), &codex, &OPEN).unwrap();
    assert_eq!(hear(&one, &claude), ["for w1"]);
    assert!(hear(&one, &codex).is_empty());
    assert!(hear(&other, &agy).is_empty(), "another Space's orchestrator is not told");
    assert!(hear(&other, &far).is_empty());

    // From an agent of another Space it goes to its own Space's orchestrator.
    other.tell(BusTarget::One("orchestrator"), "for w2", &[], &near(), &far, &OPEN).unwrap();
    assert_eq!(hear(&other, &agy), ["for w2"]);
    assert!(hear(&one, &claude).is_empty());

    // The user chose one that did not connect: it is only in `near`, and it arrives.
    let quiet = dir.memory("w3");
    let sender = agent("sender", 4);
    let chosen = agent("chosen", 2);
    quiet.connect("sender", &[], &sender, &OPEN).unwrap();
    lounge.lead("w3", Some((2, 5)), &OPEN).unwrap();
    let near = vec![Near { agent: "sender".into(), terminal: 4 }, Near { agent: "chosen".into(), terminal: 2 }];
    quiet.tell(BusTarget::One("orchestrator"), "for chosen", &[], &near, &sender, &OPEN).unwrap();
    assert_eq!(hear(&quiet, &chosen), ["for chosen"]);
}

#[test]
fn tell_orchestrator_without_one_says_who_chooses_it() {
    let dir = Dir::new();
    let claude = agent("claude", 1);
    let err = dir.memory("w1").tell(BusTarget::One("orchestrator"), "hello", &[], &near(), &claude, &OPEN).unwrap_err();
    assert!(err.contains("this Space has no orchestrator: the user chooses it in the chat of capy"), "{err}");
}

#[test]
fn peers_marks_the_orchestrator_in_line_and_data_connected_or_not() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    let memory = dir.memory("w1");
    memory.connect("backend", &[], &claude, &OPEN).unwrap();
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    let peers = memory.peers(&near(), &codex, &OPEN).unwrap();
    let line = peers.message.lines().find(|line| line.contains("terminal 1")).unwrap();
    assert!(line.contains(", orchestrator of this Space"), "{line}");
    let data = peers.data["connected"].as_array().unwrap();
    assert_eq!(data.iter().find(|one| one["terminal"] == 1).unwrap()["orchestrator"], json!(true), "{:?}", peers.data);
    assert!(data.iter().all(|one| one["terminal"] == 1 || one["orchestrator"] != json!(true)), "{:?}", peers.data);

    // Chosen but not connected: it is in `others`, also marked.
    lounge.lead("w1", Some((2, 5)), &OPEN).unwrap();
    let peers = memory.peers(&near(), &claude, &OPEN).unwrap();
    assert!(!peers.message.lines().find(|line| line.contains("terminal 1")).unwrap().contains("orchestrator of this Space"));
    let line = peers.message.lines().find(|line| line.contains("terminal 2")).unwrap();
    assert!(line.contains("orchestrator of this Space"), "{line}");
    let others = peers.data["others"].as_array().unwrap();
    assert_eq!(others.iter().find(|one| one["terminal"] == 2).unwrap()["orchestrator"], json!(true), "{:?}", peers.data);
}

#[test]
fn the_orchestrator_is_told_and_cannot_be_a_connection_name() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    let memory = dir.memory("w1");
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    let refused = memory.connect("orchestrator", &[], &codex, &OPEN).unwrap_err();
    assert!(refused.contains("orchestrator"), "{refused}");

    let reply = memory.connect("backend", &[], &claude, &OPEN).unwrap();
    assert!(reply.message.contains("You are the orchestrator of this Space"), "{}", reply.message);
    assert_eq!(reply.data["isOrchestrator"], json!(true));
    let reply = memory.connect("worker", &[], &codex, &OPEN).unwrap();
    assert!(!reply.message.contains("You are the orchestrator of this Space"), "{}", reply.message);
    assert_ne!(reply.data["isOrchestrator"], json!(true));
    assert_eq!(orchestrators(&chat(&lounge, &OPEN)).get("w1"), Some(&json!("1:5")));
}

#[test]
fn messages_and_listen_offer_the_notice_only_to_the_orchestrator() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    let memory = dir.memory("w1");
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    memory.connect("backend", &[], &claude, &OPEN).unwrap();
    memory.connect("worker", &[], &codex, &OPEN).unwrap();

    memory.tell(BusTarget::One("orchestrator"), "to orchestrator", &[], &near(), &codex, &OPEN).unwrap();
    let news = memory.messages(false, &claude).unwrap();
    assert!(news.message.contains("You are the orchestrator of this Space"), "{}", news.message);
    assert_eq!(news.data["isOrchestrator"], json!(true));
    memory.tell(BusTarget::One("worker"), "to codex", &[], &near(), &claude, &OPEN).unwrap();
    let news = memory.messages(false, &codex).unwrap();
    assert!(!news.message.contains("You are the orchestrator of this Space"), "{}", news.message);
    assert_ne!(news.data["isOrchestrator"], json!(true));

    memory.tell(BusTarget::One("orchestrator"), "listen news", &[], &near(), &codex, &OPEN).unwrap();
    let news = memory.listen(Duration::ZERO, &claude, || false).unwrap();
    assert!(news.message.contains("You are the orchestrator of this Space"), "{}", news.message);
    assert_eq!(news.data["isOrchestrator"], json!(true));
    memory.tell(BusTarget::One("worker"), "listen too", &[], &near(), &claude, &OPEN).unwrap();
    let news = memory.listen(Duration::ZERO, &codex, || false).unwrap();
    assert!(!news.message.contains("You are the orchestrator of this Space"), "{}", news.message);
    assert_ne!(news.data["isOrchestrator"], json!(true));
}

#[test]
fn listening_shows_while_listen_waits_and_clears_after_news() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    let memory = dir.memory("w1");
    let before = now_unix();
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| memory.listen(Duration::from_secs(20), &codex, || false));
        let now = wait_listening(&lounge, &OPEN, "2:5");
        let until = now["listening"]["2:5"].as_u64().unwrap();
        assert!(until >= before + 20 && until <= before + 40, "until {until}, before {before}");
        memory.tell(BusTarget::One("codex"), "wake up", &[], &near(), &claude, &OPEN).unwrap();
        assert!(waiting.join().unwrap().unwrap().message.contains("wake up"));
    });
    assert_eq!(listening(&chat(&lounge, &OPEN)).get("2:5"), None, "gone after news");
}

#[test]
fn listening_clears_when_the_caller_goes_away() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let codex = agent("codex", 2);
    let memory = dir.memory("w1");
    let gone = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| memory.listen(Duration::from_secs(20), &codex, || gone.load(Ordering::Relaxed)));
        wait_listening(&lounge, &OPEN, "2:5");
        gone.store(true, Ordering::Relaxed);
        assert!(waiting.join().unwrap().unwrap_err().contains("nobody listens"));
    });
    assert_eq!(listening(&chat(&lounge, &OPEN)).get("2:5"), None, "gone after caller left");
}

#[test]
fn another_call_of_the_same_terminal_that_ends_does_not_hide_the_one_that_goes_on() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let codex = agent("codex", 2);
    let memory = dir.memory("w1");
    let (first, second) = (AtomicBool::new(false), AtomicBool::new(false));
    std::thread::scope(|scope| {
        scope.spawn(|| memory.listen(Duration::from_secs(20), &codex, || first.load(Ordering::Relaxed)));
        wait_listening(&lounge, &OPEN, "2:5");
        let other = scope.spawn(|| memory.listen(Duration::from_secs(20), &codex, || second.load(Ordering::Relaxed)));
        std::thread::sleep(Duration::from_millis(100));
        second.store(true, Ordering::Relaxed);
        assert!(other.join().unwrap().is_err());
        wait_listening(&lounge, &OPEN, "2:5");
        first.store(true, Ordering::Relaxed);
    });
    assert_eq!(listening(&chat(&lounge, &OPEN)).get("2:5"), None);
}

#[test]
fn a_listen_that_fails_halfway_is_not_listening() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let codex = agent("codex", 2);
    let memory = dir.memory("w1");
    memory.open().unwrap();
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| memory.listen(Duration::from_secs(20), &codex, || false));
        wait_listening(&lounge, &OPEN, "2:5");
        fs::write(dir.0.join("memories/w1/.git/commondir"), "/elsewhere").unwrap();
        lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
        assert!(waiting.join().unwrap().is_err());
    });
    assert_eq!(listening(&chat(&lounge, &OPEN)).get("2:5"), None);
}

#[test]
fn an_orchestrator_whose_terminal_moved_leads_the_old_space_no_more() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    // Chosen before it ever used the bus.
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    hear(&dir.memory("w2"), &claude);
    assert_eq!(orchestrators(&chat(&lounge, &OPEN)).get("w1"), None, "it is in the other one");
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    dir.memory("w2").listen(Duration::ZERO, &claude, || false).unwrap();
    assert_eq!(orchestrators(&chat(&lounge, &OPEN)).get("w1"), None, "also if it only listens");

    // One that listens since before it moved does not take it from the Space where it is now.
    let (old, gone) = (dir.memory("w1"), AtomicBool::new(false));
    std::thread::scope(|scope| {
        scope.spawn(|| old.listen(Duration::from_secs(20), &claude, || gone.load(Ordering::Relaxed)));
        wait_listening(&lounge, &OPEN, "1:5");
        hear(&dir.memory("w2"), &claude);
        lounge.lead("w2", Some((1, 5)), &OPEN).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        gone.store(true, Ordering::Relaxed);
    });
    assert_eq!(orchestrators(&chat(&lounge, &OPEN)).get("w2"), Some(&json!("1:5")));
    assert!(dir.memory("w1").tell(BusTarget::One("orchestrator"), "hi", &[], &near(), &codex, &OPEN).is_err());
}

#[test]
fn a_quiet_listen_stays_for_grace_and_does_not_change_the_signal() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    let memory = dir.memory("w1");
    memory.connect("backend", &[], &claude, &OPEN).unwrap();
    let quiet = Duration::from_millis(30);
    assert!(memory.listen(quiet, &codex, || false).unwrap().message.starts_with("Nothing new"));
    let before = now_unix();
    let now = chat(&lounge, &OPEN);
    let until = now["listening"]["2:5"].as_u64().expect("stays during the grace");
    assert!(until > before, "until {until}, now {before}");
    let signal = dir.signal();
    assert!(memory.listen(quiet, &codex, || false).unwrap().message.starts_with("Nothing new"));
    assert_eq!(dir.signal(), signal, "a repeated quiet call does not change the signal");
    assert!(chat(&lounge, &OPEN)["listening"].get("2:5").is_some(), "still in grace");
}

fn guest(dir: &Dir, name: &str, boss: &Author) -> Author {
    let code = dir.memory("w1").invite(name, &[], boss, &OPEN).unwrap().data["code"].as_str().unwrap().to_string();
    guest_of(&dir.0.join("memories"), &code, &OPEN).unwrap()
}

#[test]
fn a_guest_of_the_orchestrator_is_not_it_and_can_write_to_it() {
    let dir = Dir::new();
    let (lounge, memory, claude) = (dir.lounge(), dir.memory("w1"), agent("claude", 1));
    memory.connect("boss", &[], &claude, &OPEN).unwrap();
    let tester = guest(&dir, "tester", &claude);
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();

    let peers = memory.peers(&near(), &tester, &OPEN).unwrap();
    let line = |name: &str| peers.message.lines().find(|line| line.starts_with(&format!("| {name} "))).unwrap().to_string();
    assert!(line("boss").contains(", orchestrator of this Space") && !line("tester").contains("orchestrator"), "{}", peers.message);
    let marked: Vec<_> = peers.data["connected"].as_array().unwrap().iter().filter(|one| one["orchestrator"] == json!(true)).map(|one| one["name"].clone()).collect();
    assert_eq!(marked, ["boss"]);

    let connected = memory.connect("tester", &[], &tester, &OPEN).unwrap();
    assert!(!connected.message.contains("You are the orchestrator"), "{}", connected.message);
    memory.tell(BusTarget::One("tester"), "go", &[], &near(), &claude, &OPEN).unwrap();
    let news = memory.messages(false, &tester).unwrap();
    assert!(news.message.contains("go") && news.data.get("isOrchestrator").is_none(), "{}", news.message);

    memory.tell(BusTarget::One("orchestrator"), "done", &[], &near(), &tester, &OPEN).unwrap();
    assert_eq!(hear(&memory, &claude), ["done"]);
    assert!(memory.tell(BusTarget::One("orchestrator"), "me", &[], &near(), &claude, &OPEN).unwrap_err().contains("you are the orchestrator"));
    assert!(memory.invite("orchestrator", &[], &claude, &OPEN).is_err(), "a guest cannot take that name");
}

#[test]
fn a_guest_listens_apart_from_its_terminal_and_leaves_nothing_when_it_ends() {
    let dir = Dir::new();
    let (lounge, memory, claude) = (dir.lounge(), dir.memory("w1"), agent("claude", 1));
    let tester = guest(&dir, "tester", &claude);
    let gone = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| memory.listen(Duration::from_secs(20), &tester, || gone.load(Ordering::Relaxed)));
        let now = wait_listening(&lounge, &OPEN, "1:5:tester");
        assert!(now["listening"].get("1:5").is_none(), "its terminal does not listen: {now}");
        gone.store(true, Ordering::Relaxed);
        assert!(waiting.join().unwrap().is_err());
    });
    assert!(listening(&chat(&lounge, &OPEN)).is_empty());

    // One that is ended while its caller leaves is not written again.
    let is_first = AtomicBool::new(true);
    let left = memory.listen(Duration::from_secs(20), &tester, || {
        if is_first.swap(false, Ordering::Relaxed) {
            memory.dismiss("tester", &claude).unwrap();
        }
        true
    });
    assert!(left.is_err());
    assert!(!fs::read_to_string(dir.bus_file()).unwrap().contains("1:5:tester"));
}
