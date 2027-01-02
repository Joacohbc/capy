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
        plans: t("Plans"),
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
    one.connect("backend", &[], &[], &claude, &OPEN).unwrap();
    one.connect("worker", &[], &[], &codex, &OPEN).unwrap();
    other.connect("front", &[], &[], &agy, &OPEN).unwrap();
    other.connect("far", &[], &[], &far, &OPEN).unwrap();
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    lounge.lead("w2", Some((3, 5)), &OPEN).unwrap();

    one.tell(BusTarget::One("orchestrator"), "for w1", &[], None, &near(), &codex, &OPEN).unwrap();
    assert_eq!(hear(&one, &claude), ["for w1"]);
    assert!(hear(&one, &codex).is_empty());
    assert!(hear(&other, &agy).is_empty(), "another Space's orchestrator is not told");
    assert!(hear(&other, &far).is_empty());

    // From an agent of another Space it goes to its own Space's orchestrator.
    other.tell(BusTarget::One("orchestrator"), "for w2", &[], None, &near(), &far, &OPEN).unwrap();
    assert_eq!(hear(&other, &agy), ["for w2"]);
    assert!(hear(&one, &claude).is_empty());

    // The user chose one that did not connect: it is only in `near`, and it arrives.
    let quiet = dir.memory("w3");
    let sender = agent("sender", 4);
    let chosen = agent("chosen", 2);
    quiet.connect("sender", &[], &[], &sender, &OPEN).unwrap();
    lounge.lead("w3", Some((2, 5)), &OPEN).unwrap();
    let near = vec![Near { agent: "sender".into(), terminal: 4 }, Near { agent: "chosen".into(), terminal: 2 }];
    quiet.tell(BusTarget::One("orchestrator"), "for chosen", &[], None, &near, &sender, &OPEN).unwrap();
    assert_eq!(hear(&quiet, &chosen), ["for chosen"]);
}

#[test]
fn tell_orchestrator_without_one_says_who_chooses_it() {
    let dir = Dir::new();
    let claude = agent("claude", 1);
    let err = dir.memory("w1").tell(BusTarget::One("orchestrator"), "hello", &[], None, &near(), &claude, &OPEN).unwrap_err();
    assert!(err.contains("this Space has no orchestrator: the user chooses it in the chat of capy"), "{err}");
}

#[test]
fn peers_marks_the_orchestrator_in_line_and_data_connected_or_not() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    let memory = dir.memory("w1");
    memory.connect("backend", &[], &[], &claude, &OPEN).unwrap();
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
    let refused = memory.connect("orchestrator", &[], &[], &codex, &OPEN).unwrap_err();
    assert!(refused.contains("orchestrator"), "{refused}");

    let reply = memory.connect("backend", &[], &[], &claude, &OPEN).unwrap();
    assert!(reply.message.contains("You are the orchestrator of this Space"), "{}", reply.message);
    assert_eq!(reply.data["isOrchestrator"], json!(true));
    let reply = memory.connect("worker", &[], &[], &codex, &OPEN).unwrap();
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
    memory.connect("backend", &[], &[], &claude, &OPEN).unwrap();
    memory.connect("worker", &[], &[], &codex, &OPEN).unwrap();

    memory.tell(BusTarget::One("orchestrator"), "to orchestrator", &[], None, &near(), &codex, &OPEN).unwrap();
    let news = memory.messages(false, &claude).unwrap();
    assert!(news.message.contains("You are the orchestrator of this Space"), "{}", news.message);
    assert_eq!(news.data["isOrchestrator"], json!(true));
    memory.tell(BusTarget::One("worker"), "to codex", &[], None, &near(), &claude, &OPEN).unwrap();
    let news = memory.messages(false, &codex).unwrap();
    assert!(!news.message.contains("You are the orchestrator of this Space"), "{}", news.message);
    assert_ne!(news.data["isOrchestrator"], json!(true));

    memory.tell(BusTarget::One("orchestrator"), "listen news", &[], None, &near(), &codex, &OPEN).unwrap();
    let news = memory.listen(Duration::ZERO, &claude, || false).unwrap();
    assert!(news.message.contains("You are the orchestrator of this Space"), "{}", news.message);
    assert_eq!(news.data["isOrchestrator"], json!(true));
    memory.tell(BusTarget::One("worker"), "listen too", &[], None, &near(), &claude, &OPEN).unwrap();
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
        memory.tell(BusTarget::One("codex"), "wake up", &[], None, &near(), &claude, &OPEN).unwrap();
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
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();
    dir.memory("w2").listen(Duration::ZERO, &claude, || false).unwrap();
    assert_eq!(orchestrators(&chat(&lounge, &OPEN)).get("w1"), None, "also if it only listens");
    assert!(dir.memory("w1").tell(BusTarget::One("orchestrator"), "hi", &[], None, &near(), &codex, &OPEN).is_err());
}

#[test]
fn a_quiet_listen_stays_for_grace_and_does_not_change_the_signal() {
    let dir = Dir::new();
    let lounge = dir.lounge();
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    let memory = dir.memory("w1");
    memory.connect("backend", &[], &[], &claude, &OPEN).unwrap();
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
    let code = dir.memory("w1").invite(name, &[], &[], boss, &OPEN).unwrap().data["code"].as_str().unwrap().to_string();
    guest_of(&dir.0.join("memories"), &code, &OPEN).unwrap()
}

#[test]
fn a_guest_of_the_orchestrator_is_not_it_and_can_write_to_it() {
    let dir = Dir::new();
    let (lounge, memory, claude) = (dir.lounge(), dir.memory("w1"), agent("claude", 1));
    memory.connect("boss", &[], &[], &claude, &OPEN).unwrap();
    let tester = guest(&dir, "tester", &claude);
    lounge.lead("w1", Some((1, 5)), &OPEN).unwrap();

    let peers = memory.peers(&near(), &tester, &OPEN).unwrap();
    let line = |name: &str| peers.message.lines().find(|line| line.starts_with(&format!("| {name} "))).unwrap().to_string();
    assert!(line("boss").contains(", orchestrator of this Space") && !line("tester").contains("orchestrator"), "{}", peers.message);
    let marked: Vec<_> = peers.data["connected"].as_array().unwrap().iter().filter(|one| one["orchestrator"] == json!(true)).map(|one| one["name"].clone()).collect();
    assert_eq!(marked, ["boss"]);

    let connected = memory.connect("tester", &[], &[], &tester, &OPEN).unwrap();
    assert!(!connected.message.contains("You are the orchestrator"), "{}", connected.message);
    memory.tell(BusTarget::One("tester"), "go", &[], None, &near(), &claude, &OPEN).unwrap();
    let news = memory.messages(false, &tester).unwrap();
    assert!(news.message.contains("go") && news.data.get("isOrchestrator").is_none(), "{}", news.message);

    memory.tell(BusTarget::One("orchestrator"), "done", &[], None, &near(), &tester, &OPEN).unwrap();
    assert_eq!(hear(&memory, &claude), ["done"]);
    assert!(memory.tell(BusTarget::One("orchestrator"), "me", &[], None, &near(), &claude, &OPEN).unwrap_err().contains("you are the orchestrator"));
    assert!(memory.invite("orchestrator", &[], &[], &claude, &OPEN).is_err(), "a guest cannot take that name");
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

fn tell(memory: &Memory, target: BusTarget, text: &str, who: &Author) -> String {
    memory.tell(target, text, &[], None, &near(), who, &OPEN).unwrap().message
}

fn clear(lounge: &Lounge, rooms: Value) -> Result<(), String> {
    lounge.clear(&serde_json::from_value::<Vec<_>>(rooms).unwrap())
}

fn texts_of(chat: &Value) -> Vec<&str> {
    chat["messages"].as_array().unwrap().iter().map(|one| one["text"].as_str().unwrap()).collect()
}

#[test]
fn an_earlier_name_reaches_its_agent_and_is_taken_while_it_is_open() {
    let dir = Dir::new();
    let memory = dir.memory("w1");
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    memory.connect("backend", &["api"], &["all"], &claude, &OPEN).unwrap();
    memory.connect("tests", &[], &[], &claude, &OPEN).unwrap();
    let again = memory.connect("docs", &["ui"], &[], &claude, &OPEN).unwrap();
    assert!(again.message.contains("Your earlier names still reach you: backend, tests"), "{}", again.message);
    assert_eq!((&again.data["topics"], &again.data["globalTopics"]), (&json!(["ui"]), &json!(["all"])), "a list that is not given stays");

    assert!(tell(&memory, BusTarget::One("backend"), "to the old name", &codex).contains("docs (terminal 1)"));
    assert_eq!(hear(&memory, &claude), ["to the old name"]);
    assert!(memory.connect("backend", &[], &[], &codex, &OPEN).unwrap_err().contains("backend is an earlier name of docs"));
    assert!(memory.invite("tests", &[], &[], &codex, &OPEN).is_err());
    memory.connect("backend", &[], &[], &claude, &OPEN).unwrap();
    assert!(tell(&memory, BusTarget::One("backend"), "once", &codex).matches("terminal 1").count() == 1);
    assert!(memory.connect("docs", &[], &[], &codex, &[(2, 5)]).is_ok(), "its terminal was closed");
}

#[test]
fn a_reply_reminds_who_has_no_name_and_who_has_messages() {
    let dir = Dir::new();
    let memory = dir.memory("w1");
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    assert!(memory.reminders(&claude).contains("run connect") && memory.name_reminder(&claude).contains("run connect"));
    memory.connect("backend", &[], &[], &claude, &OPEN).unwrap();
    assert_eq!(memory.reminders(&claude), "");
    tell(&memory, BusTarget::One("backend"), "hi", &codex);
    assert_eq!((memory.reminders(&claude).as_str(), memory.name_reminder(&claude)), ("\n(1 new message for you: run messages)", ""));
}

#[test]
fn no_agent_can_be_called_like_the_orchestrator() {
    let dir = Dir::new();
    let memory = dir.memory("w1");
    for name in ["orchestrator", "orquestador", "Orquestador", "ORCHESTRATOR-2", "-orquestador-", "orquestadora1", "2-orchestrator"] {
        assert!(memory.connect(name, &[], &[], &agent("claude", 1), &OPEN).unwrap_err().contains("the user chooses"), "{name}");
    }
    assert!(memory.connect("orchestrator-tests", &[], &[], &agent("claude", 1), &OPEN).is_ok());
}

#[test]
fn two_spaces_have_the_same_topic_without_mixing_and_there_is_a_global_one() {
    let dir = Dir::new();
    let (one, two) = (dir.memory("w1"), dir.memory("w2"));
    let (claude, codex, far) = (agent("claude", 1), agent("codex", 2), agent("far", 4));
    one.connect("backend", &["api"], &[], &claude, &OPEN).unwrap();
    two.connect("front", &["api"], &["api"], &far, &OPEN).unwrap();
    assert!(tell(&one, BusTarget::Topic("api"), "of w1", &codex).contains("heard by backend,"));
    assert!(tell(&two, BusTarget::Topic("api"), "of w2", &codex).contains("heard by front,"));
    assert!(tell(&one, BusTarget::GlobalTopic("api"), "of all", &codex).contains("the global topic api: heard by front,"));
    assert_eq!((hear(&one, &claude), hear(&two, &far)), (vec!["of w1".to_string()], vec!["of w2".into(), "of all".into()]));
    let old = one.messages(true, &claude).unwrap().message;
    assert!(old.contains("of w1") && old.contains("of all") && !old.contains("of w2"), "{old}");
    assert!(tell(&dir.memory("w3"), BusTarget::Topic("api"), "x", &codex).contains("A global topic api has followers"));

    let events = |memory: &Memory| memory.events().unwrap().0.into_iter().map(|event| (event.what, event.to)).collect::<Vec<_>>();
    assert!(!events(&one).iter().any(|(what, _)| what == "of w2"));
    assert!(events(&one).contains(&("of w1".into(), vec!["api".into()])));
    let shown = chat(&dir.lounge(), &OPEN);
    assert_eq!(shown["topics"]["api@w1"], json!({ "name": "api", "space": "w1", "followers": ["backend"], "isOver": false, "endedBy": null }));
    assert_eq!((&shown["topics"]["api"]["space"], &shown["messages"][0]["target"]), (&Value::Null, &json!("api@w1")));
}

#[test]
fn a_topic_ends_when_nobody_follows_it_or_who_follows_it_says_so() {
    let dir = Dir::new();
    let (memory, lounge) = (dir.memory("w1"), dir.lounge());
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    let state = |open: &[Open]| {
        let shown = chat(&lounge, open);
        (shown["topics"]["api@w1"]["isOver"] == true, shown["topics"]["api@w1"]["endedBy"].clone())
    };
    // Nobody follows it yet, and who wrote is there.
    tell(&memory, BusTarget::Topic("api"), "anyone?", &codex);
    assert_eq!(state(&OPEN), (false, Value::Null));
    assert_eq!(state(&[(1, 5)]), (true, Value::Null), "who wrote has gone");
    memory.connect("backend", &["api"], &[], &claude, &OPEN).unwrap();
    assert!(!state(&OPEN).0);
    assert!(state(&[(2, 5)]).0, "its only follower was closed");

    assert!(memory.topic_done("api", false, true, &codex).unwrap_err().contains("only who follows it"));
    assert!(memory.topic_done("api", true, true, &claude).is_err(), "it follows the one of the Space");
    memory.topic_done("api", false, true, &claude).unwrap();
    assert_eq!(state(&OPEN), (true, json!("backend")));
    assert_eq!(texts_of(&chat(&lounge, &OPEN)), ["anyone?"], "ending deletes nothing");
    tell(&memory, BusTarget::Topic("api"), "one more", &codex);
    assert_eq!((state(&OPEN), hear(&memory, &claude)), ((false, Value::Null), vec!["one more".to_string()]));
    memory.topic_done("api", false, true, &claude).unwrap();
    memory.connect("backend", &["api"], &[], &claude, &OPEN).unwrap();
    assert!(!state(&OPEN).0, "following it opens it again");

    memory.topic_done("api", false, false, &claude).unwrap();
    assert!(state(&OPEN).0, "its only follower left");
    lounge.say(serde_json::from_value(json!({ "topic": "api@w1" })).unwrap(), "from the user", &[], &near(), &OPEN).unwrap();
    assert!(!state(&OPEN).0 && !state(&[]).0, "the user is always there");
    tell(&memory, BusTarget::Topic("api"), "me too", &codex);
    assert!(!state(&[]).0, "what the user wrote still waits");
    assert!(lounge.say(serde_json::from_value(json!({ "topic": "api@../x" })).unwrap(), "x", &[], &near(), &OPEN).is_err());
}

#[test]
fn only_what_the_user_saw_of_a_conversation_is_cleared() {
    let dir = Dir::new();
    let (memory, lounge) = (dir.memory("w1"), dir.lounge());
    let (claude, codex, agy) = (agent("claude", 1), agent("codex", 2), agent("agy", 3));
    memory.connect("backend", &["api"], &[], &claude, &OPEN).unwrap();
    tell(&memory, BusTarget::One("user"), "1 to the user", &claude);
    tell(&memory, BusTarget::One("codex"), "2 between them", &claude);
    tell(&memory, BusTarget::Space, "3 to the space", &codex);
    tell(&memory, BusTarget::Topic("api"), "4 on api", &codex);
    lounge.say(serde_json::from_value(json!({ "direct": [[1, 5]] })).unwrap(), "5 from the user", &[], &near(), &OPEN).unwrap();
    let before = chat(&lounge, &OPEN);
    let waiting: Vec<_> = before["messages"].as_array().unwrap().iter().map(|one| one["waiting"].clone()).collect();
    assert_eq!(waiting, [json!([]), json!(["codex"]), json!(["backend"]), json!(["backend"]), json!(["backend"])]);

    // One more arrives while the user confirms.
    tell(&memory, BusTarget::One("user"), "6 late", &claude);
    clear(&lounge, json!([{ "room": { "direct": [[1, 5]] }, "until": 5 }])).unwrap();
    assert_eq!(texts_of(&chat(&lounge, &OPEN)), ["2 between them", "3 to the space", "4 on api", "6 late"]);
    assert_eq!(hear(&memory, &claude), ["3 to the space", "4 on api"], "what was not delivered went too");

    tell(&memory, BusTarget::Topic("api"), "7 late on api", &agy);
    clear(&lounge, json!([{ "room": { "topic": "api@w1" }, "until": 6 }])).unwrap();
    assert_eq!(chat(&lounge, &OPEN)["topics"]["api@w1"]["followers"], json!(["backend"]), "it goes on with what came later");
    clear(&lounge, json!([{ "room": { "topic": "api@w1" }, "until": 7 }, { "room": { "direct": [[2, 5], [1, 5]] }, "until": 7 }])).unwrap();
    let after = chat(&lounge, &OPEN);
    assert_eq!((texts_of(&after), &after["topics"]), (vec!["3 to the space", "6 late"], &json!({})));
    assert!(memory.topic_done("api", false, false, &claude).is_err(), "nobody follows it");
    assert!(!memory.events().unwrap().0.iter().any(|event| event.what.contains("on api")));
    for room in [json!("global"), json!({ "space": "w1" })] {
        assert!(clear(&lounge, json!([{ "room": room, "until": 99 }])).is_err());
    }
    assert_eq!(texts_of(&chat(&lounge, &OPEN)).len(), 2);
}

#[test]
fn clearing_while_agents_write_loses_none_of_the_new_ones() {
    let dir = Dir::new();
    let (memory, lounge) = (dir.memory("w1"), dir.lounge());
    let claude = agent("claude", 1);
    tell(&memory, BusTarget::One("codex"), "old", &claude);
    std::thread::scope(|scope| {
        for n in 0..10 {
            let (dir, claude) = (&dir, &claude);
            scope.spawn(move || tell(&dir.memory("w1"), BusTarget::One("codex"), &format!("new {n}"), claude));
        }
        scope.spawn(|| clear(&lounge, json!([{ "room": { "direct": [[1, 5], [2, 5]] }, "until": 1 }])).unwrap());
    });
    assert_eq!(hear(&memory, &agent("codex", 2)).len(), 10);
}

#[test]
fn a_bus_from_before_keeps_its_topics_as_global_and_an_older_capy_reads_the_new_one() {
    let dir = Dir::new();
    let (memory, claude) = (dir.memory("w1"), agent("claude", 1));
    memory.connect("backend", &["ui"], &["api"], &claude, &OPEN).unwrap();
    memory.connect("server", &[], &[], &claude, &OPEN).unwrap();
    tell(&memory, BusTarget::Topic("ui"), "new", &claude);
    let mut file: Value = serde_json::from_slice(&fs::read(dir.bus_file()).unwrap()).unwrap();
    // What a version before this one knows: a text for the topic, and no other kind of channel.
    assert_eq!(file["messages"][0]["to"], json!({ "topic": "ui@w1" }));
    assert_eq!(file["heard"]["1:5"]["connection"]["topics"], json!({ "api": 0, "ui@w1": 0 }));

    file.as_object_mut().unwrap().remove("topics");
    file["heard"]["1:5"]["connection"].as_object_mut().unwrap().remove("before");
    file["messages"][0]["to"] = json!({ "topic": "api" });
    fs::write(dir.bus_file(), file.to_string()).unwrap();
    let shown = chat(&dir.lounge(), &OPEN);
    assert_eq!(shown["topics"]["api"], json!({ "name": "api", "space": null, "followers": ["server"], "isOver": false, "endedBy": null }));
    tell(&memory, BusTarget::GlobalTopic("api"), "still there", &agent("codex", 2));
    assert_eq!(hear(&memory, &claude), ["still there"]);
}

#[test]
fn a_topic_does_not_wait_for_a_guest_that_was_dismissed() {
    let dir = Dir::new();
    let (memory, claude) = (dir.memory("w1"), agent("claude", 1));
    let code = memory.invite("tester", &[], &[], &claude, &OPEN).unwrap().data["code"].as_str().unwrap().to_string();
    let tester = guest_of(&dir.0.join("memories"), &code, &OPEN).unwrap();
    tell(&memory, BusTarget::Topic("api"), "anyone?", &tester);
    let is_over = || chat(&dir.lounge(), &OPEN)["topics"]["api@w1"]["isOver"] == true;
    assert!(!is_over());
    memory.dismiss("tester", &claude).unwrap();
    assert!(is_over());
}

#[test]
fn an_answer_says_which_message_it_is_for_if_the_agent_could_read_it() {
    let dir = Dir::new();
    let (memory, lounge) = (dir.memory("w1"), dir.lounge());
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    let say = |room: Value, text: &str| lounge.say(serde_json::from_value(room).unwrap(), text, &[], &near(), &OPEN).unwrap();
    say(json!({ "direct": [[1, 5]] }), "Which port?");
    let heard = memory.messages(false, &claude).unwrap();
    assert!(heard.message.contains("\n#1 ") && heard.message.contains("--reply-to"), "{}", heard.message);
    assert_eq!(heard.data["messages"][0]["number"], 1);

    let answer = |who: &Author, number, text: &str| memory.tell(BusTarget::One("user"), text, &[], Some(number), &near(), who, &OPEN).map(|reply| reply.message);
    answer(&claude, 1, "80").unwrap();
    assert!(answer(&codex, 1, "x").unwrap_err().contains("not for you"));
    assert!(answer(&claude, 9, "x").unwrap_err().contains("no message #9"));
    assert_eq!(chat(&lounge, &OPEN)["messages"][1]["replyTo"], 1);
    memory.tell(BusTarget::One("codex"), "see", &[], Some(1), &near(), &claude, &OPEN).unwrap();
    assert!(memory.messages(false, &codex).unwrap().message.contains("from claude (terminal 1), answering #1:"));

    say(json!({ "direct": [[1, 5]] }), "Forget it");
    clear(&lounge, json!([{ "room": { "direct": [[1, 5]] }, "until": 4 }])).unwrap();
    assert!(answer(&claude, 4, "done").unwrap().contains("#4 is no longer there"));
    assert_eq!(chat(&lounge, &OPEN)["messages"].as_array().unwrap().last().unwrap()["replyTo"], 4);
}

#[test]
fn a_follower_that_moved_to_another_space_can_answer_what_it_heard_there() {
    let dir = Dir::new();
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    dir.memory("w1").connect("backend", &["api"], &[], &claude, &OPEN).unwrap();
    tell(&dir.memory("w1"), BusTarget::Topic("api"), "ready?", &codex);
    let moved = dir.memory("w2");
    assert_eq!(hear(&moved, &claude), ["ready?"]);
    assert!(moved.tell(BusTarget::One("2"), "yes", &[], Some(1), &near(), &claude, &OPEN).is_ok());
}

#[test]
fn the_chat_tells_who_got_each_message_and_who_did_not() {
    let dir = Dir::new();
    let (memory, lounge) = (dir.memory("w1"), dir.lounge());
    let (claude, codex, far) = (agent("claude", 1), agent("codex", 2), agent("far", 4));
    memory.connect("backend", &["api"], &[], &claude, &OPEN).unwrap();
    memory.connect("tests", &["api"], &[], &codex, &OPEN).unwrap();
    dir.memory("w2").connect("front", &[], &[], &far, &OPEN).unwrap();
    for room in [json!({ "topic": "api@w1" }), json!({ "space": "w1" }), json!("global")] {
        lounge.say(serde_json::from_value(room).unwrap(), "hi", &[], &near(), &OPEN).unwrap();
    }
    hear(&memory, &claude);
    let who = |open: &[Open]| chat(&lounge, open)["messages"].as_array().unwrap().iter().map(|one| (one["heard"].clone(), one["waiting"].clone())).collect::<Vec<_>>();
    assert_eq!(who(&OPEN), [(json!(["backend"]), json!(["tests"])), (json!(["backend"]), json!(["tests"])), (json!(["backend"]), json!(["tests", "front"]))]);
    assert_eq!(who(&[(1, 5)])[2].1, json!([]), "who closed is not waiting");
    assert_eq!(chat(&lounge, &[(1, 5), (3, 5)])["known"], json!(["1:5"]));
}

#[test]
fn who_got_a_message_stays_when_it_moves_or_closes_and_who_wrote_does_not_wait_for_it() {
    let dir = Dir::new();
    let (memory, lounge) = (dir.memory("w1"), dir.lounge());
    let (claude, codex) = (agent("claude", 1), agent("codex", 2));
    tell(&memory, BusTarget::Space, "hi", &codex);
    assert_eq!(chat(&lounge, &OPEN)["known"], json!(["2:5"]), "it only wrote");
    hear(&memory, &claude);
    dir.memory("w2").messages(false, &claude).unwrap();
    memory.connect("later", &[], &[], &claude, &OPEN).unwrap();
    let first = |open: &[Open]| chat(&lounge, open)["messages"][0].clone();
    assert_eq!((&first(&OPEN)["heard"], &first(&OPEN)["waiting"]), (&json!(["claude"]), &json!([])));
    assert_eq!(first(&[])["heard"], json!(["claude"]));
}
