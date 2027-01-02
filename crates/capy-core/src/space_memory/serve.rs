//! What a command of the memory or the bus does, for whoever has it: the window, or the command
//! itself when there is no window (D83).

use super::{Attached, Author, BusTarget, Memory, Near, Open};
use crate::control::{Reply, Request};
use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

/// Seconds of one request of `listen`: less than what the clients of MCP give to a tool.
pub const LISTEN_SLICE: u64 = 50;
/// How often a listening guest checks that its inviting terminal is still open.
const GUEST_CHECK: Duration = Duration::from_secs(5);

/// The agents of the Space, and what is known of the terminals at each moment.
pub struct Around<'a> {
    pub near: Vec<Near>,
    /// What `remember --files` copies, already read.
    pub files: Vec<Attached>,
    pub open: &'a dyn Fn() -> Result<Vec<Open>, String>,
    /// Nobody waits for the answer any more.
    pub is_gone: &'a dyn Fn() -> bool,
}

/// The terminal whose Space and agents the request asks about.
pub fn asker_terminal(caller: Option<u64>, guest: Option<&Author>) -> Option<u64> {
    guest.map(|author| author.terminal).or(caller)
}

/// Runs one of [`super::COMMANDS`], already checked against the catalogue.
pub fn serve(memory: &Memory, request: &Request, author: &Author, around: &Around) -> Result<Reply, String> {
    let args = &request.args;
    let text = |name: &str| args.get(name).and_then(Value::as_str);
    let is = |name: &str| args.get(name).is_some_and(|value| value == true);
    let many = |name: &str| args.get(name).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
    let name = text("name").unwrap_or_default();
    let open = around.open;
    let mut reply = match request.command.as_str() {
        "invite" if is("end") => memory.dismiss(name, author)?,
        "invite" => memory.invite(name, &many("topics"), &many("global-topics"), author, &open()?)?,
        "connect" => memory.connect(name, &topics_of(args, "topics")?, &topics_of(args, "global-topics")?, author, &open()?)?,
        "topic" if is("end") == is("leave") => return Err("choose one: end, when its work is done, or leave, to hear it no more".into()),
        "topic" => memory.topic_done(name, is("global"), is("end"), author)?,
        "peers" => memory.peers(&around.near, author, &open()?)?,
        "tell" => {
            let target = target_of(text("to"), text("topic"), is("global"))?;
            memory.tell(target, text("text").unwrap_or_default(), &many("files"), args.get("reply-to").and_then(Value::as_u64), &around.near, author, &open()?)?
        }
        "listen" => {
            let mut checked = Instant::now();
            let mut heard = memory.listen(listen_time(request), author, || {
                if (around.is_gone)() {
                    return true;
                }
                if author.guest.is_none() || checked.elapsed() < GUEST_CHECK {
                    return false;
                }
                checked = Instant::now();
                !open().is_ok_and(|open| open.contains(&(author.terminal, author.started)))
            })?;
            heard.message += memory.name_reminder(author);
            return Ok(heard);
        }
        _ => memory.run(request, &around.files, author)?,
    };
    reply.message += &if request.command == "messages" { memory.name_reminder(author).into() } else { memory.reminders(author) };
    Ok(reply)
}

/// The answer of a `listen` that heard nothing.
pub fn quiet(seconds: u64) -> Reply {
    Reply { ok: true, message: format!("Nothing new in {seconds} seconds. Call listen again to go on."), data: json!({ "quiet": true, "messages": [], "changes": [] }) }
}

pub fn listen_time(request: &Request) -> Duration {
    Duration::from_secs(asked_seconds(request).unwrap_or(LISTEN_SLICE))
}

pub fn asked_seconds(request: &Request) -> Option<u64> {
    request.args.get("seconds").and_then(Value::as_u64)
}

/// An empty list could be read as leaving them all, and as not changing them.
fn topics_of<'a>(args: &'a Map<String, Value>, name: &str) -> Result<Vec<&'a str>, String> {
    match args.get(name).and_then(Value::as_array) {
        Some(list) if list.is_empty() => Err(format!("{name} is empty: leave it out to keep the topics you have, or use topic with leave to hear one no more")),
        list => Ok(list.into_iter().flatten().filter_map(Value::as_str).collect()),
    }
}

fn target_of<'a>(to: Option<&'a str>, topic: Option<&'a str>, is_global: bool) -> Result<BusTarget<'a>, String> {
    match (to, topic, is_global) {
        (Some(to), None, false) => Ok(BusTarget::One(to)),
        (None, Some(topic), false) => Ok(BusTarget::Topic(topic)),
        (None, Some(topic), true) => Ok(BusTarget::GlobalTopic(topic)),
        (None, None, true) => Ok(BusTarget::Global),
        (None, None, false) => Ok(BusTarget::Space),
        _ => Err("choose only one: an agent, or a topic, or global".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_of_topics_is_not_taken_for_one_that_is_missing() {
        let args = json!({ "topics": [], "global-topics": ["api"] });
        let args = args.as_object().unwrap();
        assert!(topics_of(args, "topics").unwrap_err().contains("leave it out"));
        assert_eq!((topics_of(args, "global-topics"), topics_of(args, "other")), (Ok(vec!["api"]), Ok(vec![])));
    }

    #[test]
    fn a_guest_asks_about_the_terminal_that_invited_it() {
        let guest = Author { terminal: 9, guest: Some("tester".into()), ..Author::default() };
        assert_eq!(asker_terminal(Some(7), None), Some(7));
        assert_eq!(asker_terminal(None, None), None);
        assert_eq!(asker_terminal(Some(7), Some(&guest)), Some(9));
        assert_eq!(asker_terminal(None, Some(&guest)), Some(9));
    }

    #[test]
    fn a_message_has_one_kind_of_target() {
        assert_eq!(target_of(None, None, false), Ok(BusTarget::Space));
        assert_eq!(target_of(Some("api"), None, false), Ok(BusTarget::One("api")));
        assert_eq!(target_of(None, Some("api"), false), Ok(BusTarget::Topic("api")));
        assert_eq!(target_of(None, Some("api"), true), Ok(BusTarget::GlobalTopic("api")));
        assert_eq!(target_of(None, None, true), Ok(BusTarget::Global));
        assert!(target_of(Some("api"), None, true).is_err() && target_of(Some("a"), Some("b"), false).is_err());
    }
}
