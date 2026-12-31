//! What the agents of a Space tell each other, and what each one already heard: messages, and the
//! changes of the memory. It is next to the memory and not in its history: a message is for now.

use super::repo::{read_plain, Repo};
use super::{iso, marked, now_unix, one_line, reply, Author, Memory, NOTICE, NOTICE_DATA};
use crate::control::Reply;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const MAX_MESSAGES: usize = 200;
const MAX_READERS: usize = 200;
const MAX_FILE: usize = 8 * 1024 * 1024;
/// The changes that are looked at, and those that are shown.
const LOOKED: usize = 200;
const SHOWN: usize = 20;
const LOOK_EVERY: Duration = Duration::from_millis(250);

pub const NEWS_LOST: &str = "the history of the memory was rewritten: run memory to see how it is now";

/// Who a message is for, as the window found it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recipient {
    pub agent: String,
    pub terminal: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Message {
    number: u64,
    at: u64,
    by: Author,
    to: Vec<Recipient>,
    text: String,
}

/// What an agent already heard.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Heard {
    message: u64,
    /// The last commit of the memory. Empty: there was none.
    commit: Option<String>,
    at: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Bus {
    last: u64,
    messages: Vec<Message>,
    heard: BTreeMap<String, Heard>,
}

/// Something that happened in a Space, for the window and for the agents.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Event {
    pub id: String,
    /// Seconds since 1970.
    pub at: u64,
    /// None: the user, or a program, outside of capy.
    pub by: Option<String>,
    pub kind: &'static str,
    pub what: String,
    /// Of a task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Of a message.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<Recipient>,
    #[serde(skip)]
    terminal: Option<u64>,
    #[serde(skip)]
    conversation: Option<String>,
}

impl Event {
    /// From a commit of the memory. None: one that only keeps the index.
    pub fn of_commit(id: &str, at: u64, is_capy: bool, message: &str) -> Option<Self> {
        let subject = message.lines().next().unwrap_or_default();
        if is_capy && matches!(subject, "Create the memory" | "Update the index") {
            return None;
        }
        let signature = message.lines().rev().find_map(|line| line.strip_prefix("By ")).filter(|_| is_capy);
        let (by, place) = signature.and_then(|line| line.rsplit_once(" in terminal ")).unzip();
        let (terminal, conversation) = place.map_or((None, None), |place| {
            let (terminal, conversation) = place.split_once(", conversation ").map_or((place, None), |(t, c)| (t, Some(c.to_string())));
            (terminal.parse().ok(), conversation)
        });
        let (kind, what, state) = if by.is_some() { said_by_an_agent(subject) } else if is_capy { ("outside", String::new(), None) } else { ("other", subject.into(), None) };
        Some(Self { id: id.into(), at, by: by.map(one_line), kind, what: one_line(&what), state, to: vec![], terminal, conversation })
    }

    fn of_message(message: &Message) -> Self {
        Self {
            id: format!("m{}", message.number),
            at: message.at,
            by: Some(one_line(message.by.name())),
            kind: "message",
            what: one_line(&message.text),
            state: None,
            to: message.to.clone(),
            terminal: Some(message.by.terminal),
            conversation: message.by.conversation.clone(),
        }
    }

    fn is_of(&self, author: &Author) -> bool {
        let same_talk = author.conversation.is_some() && self.conversation == author.conversation;
        self.by.as_deref() == Some(author.name()) && (same_talk || self.terminal == Some(author.terminal))
    }

    /// A line for an agent.
    pub fn line(&self) -> String {
        let what = match (self.kind, &self.state) {
            ("topic", _) => format!("wrote the topic {}", self.what),
            ("decision", _) => format!("decided: {}", self.what),
            ("task", Some(state)) => format!("task {} is {state}", self.what),
            ("result", _) => "ended a turn".into(),
            ("outside", _) => "changed files of the memory by hand".into(),
            _ => self.what.clone(),
        };
        format!("| {} {}: {what}", iso(self.at), self.by.as_deref().unwrap_or("the user"))
    }
}

/// The messages of the commits that [`Memory`] makes.
fn said_by_an_agent(subject: &str) -> (&'static str, String, Option<String>) {
    if let Some((id, state, text)) = subject.strip_prefix("Task ").and_then(|rest| {
        let (head, text) = rest.split_once(": ")?;
        let (id, state) = head.split_once(", ")?;
        Some((id, state, text))
    }) {
        return ("task", format!("{id} {text}"), Some(state.into()));
    }
    match (subject.strip_prefix("Remember "), subject.strip_prefix("Decide: "), subject) {
        (Some(topic), ..) => ("topic", topic.into(), None),
        (_, Some(title), _) => ("decision", title.into(), None),
        (.., "Report a result") => ("result", String::new(), None),
        _ => ("other", subject.into(), None),
    }
}

/// One terminal, until it is closed: another one may get its number one day.
fn reader(author: &Author) -> String {
    format!("{}:{}", author.terminal, author.started)
}

impl Message {
    fn is_for(&self, author: &Author) -> bool {
        self.at >= author.started && self.to.iter().any(|to| to.terminal == author.terminal)
    }

    fn page(&self) -> String {
        marked(&format!("{} from {} (terminal {}):\n{}", iso(self.at), one_line(self.by.name()), self.by.terminal, self.text))
    }
}

impl Bus {
    fn unheard(&self, author: &Author) -> Vec<&Message> {
        let last = self.heard.get(&reader(author)).map_or(0, |heard| heard.message);
        self.messages.iter().filter(|message| message.number > last && message.is_for(author)).collect()
    }

    fn hear(&mut self, author: &Author) -> &mut Heard {
        if self.heard.len() >= MAX_READERS && !self.heard.contains_key(&reader(author)) {
            let oldest = self.heard.iter().min_by_key(|(_, heard)| heard.at).map(|(name, _)| name.clone());
            oldest.map(|name| self.heard.remove(&name));
        }
        let heard = self.heard.entry(reader(author)).or_default();
        heard.at = now_unix();
        heard
    }
}

fn load(repo: &Repo) -> Result<Bus, String> {
    let path = repo.beside("messages.json");
    let Some((bytes, is_cut)) = read_plain(&path, MAX_FILE)? else { return Ok(Bus::default()) };
    if is_cut {
        return Err(format!("{} is too large", path.display()));
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("{} is not valid, and the user has to correct or remove it: {}", path.display(), one_line(&e.to_string())))
}

/// Changes the bus, one at a time, of any process.
fn change<T>(repo: &Repo, how: impl FnOnce(&mut Bus) -> Result<T, String>) -> Result<T, String> {
    let _turn = repo.lock_as("bus")?;
    let mut bus = load(repo)?;
    let result = how(&mut bus)?;
    repo.write_beside("messages.json", &serde_json::to_vec(&bus).unwrap_or_default())?;
    Ok(result)
}

impl Memory {
    /// `tell`: stays until each one that it is for hears it, also if capy restarts.
    pub fn tell(&self, to: Vec<Recipient>, text: &str, author: &Author) -> Result<(), String> {
        if to.is_empty() {
            return Err("nobody would hear it".into());
        }
        change(&self.repo, |bus| {
            bus.last += 1;
            bus.messages.push(Message { number: bus.last, at: now_unix(), by: author.clone(), to, text: text.trim_end().into() });
            let extra = bus.messages.len().saturating_sub(MAX_MESSAGES);
            bus.messages.drain(..extra);
            Ok(())
        })?;
        self.repo.announce();
        Ok(())
    }

    /// `messages`: the new ones for this agent, or the last ones of the Space.
    pub fn messages(&self, all: bool, author: &Author) -> Result<Reply, String> {
        if all {
            let bus = load(&self.repo)?;
            let from = bus.messages.len().saturating_sub(SHOWN);
            return Ok(told(&bus.messages[from..].iter().collect::<Vec<_>>(), "No messages in this Space yet."));
        }
        change(&self.repo, |bus| {
            let reply = told(&bus.unheard(author), "No new messages for you.");
            let last = bus.last;
            bus.hear(author).message = last;
            Ok(reply)
        })
    }

    /// How many messages this agent has not heard.
    pub fn unheard(&self, author: &Author) -> usize {
        load(&self.repo).map_or(0, |bus| bus.unheard(author).len())
    }

    /// The agent saw the memory as it was in this commit.
    pub(super) fn note_seen(&self, commit: Option<String>, author: &Author) -> Result<(), String> {
        change(&self.repo, |bus| {
            bus.hear(author).commit = Some(commit.unwrap_or_default());
            Ok(())
        })
    }

    /// `wait`: until there is a message for this agent, or another one changes the memory. What
    /// happened since it last looked counts, so nothing is missed between two calls.
    pub fn wait(&self, limit: Duration, author: &Author, is_gone: impl Fn() -> bool) -> Result<Reply, String> {
        self.repo.check_git()?;
        let end = Instant::now() + limit;
        loop {
            let signal = self.repo.signal();
            if let Some(reply) = self.news(author)? {
                return Ok(reply);
            }
            while self.repo.signal() == signal {
                if is_gone() {
                    return Err("nobody waits any more".into());
                }
                if Instant::now() >= end {
                    return Ok(reply(format!("Nothing new in {} seconds. Call wait again to go on.", limit.as_secs()), json!({ "messages": [], "changes": [] })));
                }
                std::thread::sleep(LOOK_EVERY.min(limit));
            }
        }
    }

    fn news(&self, author: &Author) -> Result<Option<Reply>, String> {
        change(&self.repo, |bus| {
            let known = bus.heard.get(&reader(author)).and_then(|heard| heard.commit.clone());
            let (head, changes) = match known.as_deref() {
                // The first time, what comes from now on.
                None => (self.repo.log(None, 1)?.0, vec![]),
                Some("") => self.repo.log(None, LOOKED)?,
                Some(commit) => match self.repo.log(Some(commit), LOOKED) {
                    Ok(log) => log,
                    // Once: the next time it starts from here.
                    Err(e) if self.repo.has_commit(commit) => return Err(e),
                    Err(_) => {
                        let head = self.repo.log(None, 1)?.0;
                        bus.hear(author).commit = Some(head.unwrap_or_default());
                        return Ok(Some(reply(NEWS_LOST.into(), json!({ "messages": [], "changes": [] }))));
                    }
                },
            };
            let changes: Vec<Event> = changes.into_iter().filter(|event| !event.is_of(author)).collect();
            let messages: Vec<Message> = bus.unheard(author).into_iter().cloned().collect();
            let last = bus.last;
            let heard = bus.hear(author);
            heard.message = last;
            heard.commit = Some(head.or(known).unwrap_or_default());
            if changes.is_empty() && messages.is_empty() {
                return Ok(None);
            }
            let mut parts = vec![NOTICE.to_string()];
            parts.extend(messages.iter().map(Message::page));
            if !changes.is_empty() {
                let mut lines = vec!["Changes of the memory, the newest first; read them with memory or tasks:".to_string()];
                lines.extend(changes.iter().take(SHOWN).map(Event::line));
                lines.extend(super::and_more(changes.len(), SHOWN));
                parts.push(lines.join("\n"));
            }
            let data = json!({ "notice": NOTICE_DATA, "messages": messages.iter().map(data_of).collect::<Vec<_>>(), "changes": changes.iter().take(SHOWN).collect::<Vec<_>>() });
            Ok(Some(reply(parts.join("\n\n"), data)))
        })
    }

    /// The last things that happened, the newest first, and the file that changes with each one.
    pub fn events(&self) -> Result<(Vec<Event>, String), String> {
        self.repo.make_root()?;
        let mut events: Vec<Event> = load(&self.repo)?.messages.iter().rev().take(SHOWN).map(Event::of_message).collect();
        // Without git there are still messages.
        if self.repo.check_git().is_ok() {
            events.extend(self.repo.log(None, LOOKED)?.1);
        }
        events.sort_by_key(|event| std::cmp::Reverse(event.at));
        events.truncate(SHOWN);
        Ok((events, self.repo.beside("changed").to_string_lossy().into_owned()))
    }
}

fn data_of(message: &Message) -> serde_json::Value {
    json!({ "from": one_line(message.by.name()), "terminal": message.by.terminal, "at": iso(message.at), "text": message.text })
}

fn told(messages: &[&Message], none: &str) -> Reply {
    if messages.is_empty() {
        return reply(none.into(), json!({ "messages": [] }));
    }
    let parts = std::iter::once(format!("Messages, the newest last. Answer one with tell <terminal>. {NOTICE}")).chain(messages.iter().map(|message| message.page()));
    reply(parts.collect::<Vec<_>>().join("\n\n"), json!({ "notice": NOTICE_DATA, "messages": messages.iter().map(|message| data_of(message)).collect::<Vec<_>>() }))
}
