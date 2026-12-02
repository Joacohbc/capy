//! `capy pet …`: lets an agent (or the user) talk to the pets of the running capy window from a
//! terminal. The CLI parses argv into a [`PetRequest`], sends it as one line over `ui.sock`
//! (`pet <json>`), and prints the [`PetReply`]. Inside a capy terminal `CAPY_SESSION_ID` names the
//! session, so the command reaches the pet linked to that terminal without naming it.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Longest text a pet says, in characters.
pub const MAX_SAY: usize = 140;
/// Longest pet name or id accepted in `--pet`.
const MAX_PET: usize = 64;
/// What `emote` can ask for.
pub const EMOTES: &[&str] = &["happy", "jump", "sit", "sleep", "wake"];
/// Version of the request line; the UI rejects others.
pub const PET_PROTOCOL: u32 = 1;

pub const USAGE: &str = "usage: capy pet <command> [--pet <name>]

  list                 list the pets (* marks the one linked to this terminal)
  say <text>           show a speech bubble (up to 140 characters)
  emote <name>         happy | jump | sit | sleep | wake
  link                 link the pet to this terminal: it reacts to its agent
  unlink               unlink the pet from this terminal

Without --pet, the pet linked to this terminal is used (or the only pet).";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum PetAction {
    List,
    Say { text: String },
    Emote { emote: String },
    Link,
    Unlink,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetRequest {
    pub v: u32,
    #[serde(flatten)]
    pub action: PetAction,
    /// A pet's name or id, from `--pet`.
    pub pet: Option<String>,
    /// The capy terminal the command runs in (`CAPY_SESSION_ID`), if any.
    pub session: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub linked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetReply {
    pub ok: bool,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub pets: Vec<PetInfo>,
}

/// Text a pet may show: no control characters, runs of whitespace collapsed, at most [`MAX_SAY`] characters.
pub fn clean_text(text: &str) -> String {
    let flat: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    flat.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_SAY).collect()
}

/// `capy pet` arguments (after `pet`) and the `CAPY_SESSION_ID` value → a request, or an error to print.
pub fn parse_pet_args(args: &[String], session: Option<&str>) -> Result<PetRequest, String> {
    let mut pet = None;
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == "--pet" {
            let name = it.next().ok_or("--pet needs a pet name or id")?.trim();
            if name.is_empty() || name.chars().count() > MAX_PET {
                return Err("--pet needs a pet name or id".into());
            }
            pet = Some(name.to_string());
        } else if let Some(name) = arg.strip_prefix("--pet=") {
            let name = name.trim();
            if name.is_empty() || name.chars().count() > MAX_PET {
                return Err("--pet needs a pet name or id".into());
            }
            pet = Some(name.to_string());
        } else {
            rest.push(arg.as_str());
        }
    }
    let session = session.and_then(|s| s.trim().parse::<u64>().ok());
    let (command, tail) = rest.split_first().ok_or_else(|| USAGE.to_string())?;
    let action = match *command {
        "list" if tail.is_empty() => PetAction::List,
        "say" => {
            let text = clean_text(&tail.join(" "));
            if text.is_empty() {
                return Err("say needs a text".into());
            }
            PetAction::Say { text }
        }
        "emote" => match tail {
            [emote] if EMOTES.contains(emote) => PetAction::Emote { emote: emote.to_string() },
            _ => return Err(format!("emote needs one of: {}", EMOTES.join(", "))),
        },
        "link" | "unlink" if tail.is_empty() => {
            if session.is_none() {
                return Err(format!("{command} only works inside a capy terminal (CAPY_SESSION_ID is not set)"));
            }
            if *command == "link" { PetAction::Link } else { PetAction::Unlink }
        }
        _ => return Err(USAGE.to_string()),
    };
    Ok(PetRequest { v: PET_PROTOCOL, action, pet, session })
}

/// The `ui.sock` line for a request.
pub fn request_line(request: &PetRequest) -> String {
    format!("pet {}\n", serde_json::to_string(request).unwrap_or_default())
}

/// A `ui.sock` line → the request it carries, if it is a valid pet request of this version.
pub fn parse_request_line(line: &str) -> Option<PetRequest> {
    let json = line.trim().strip_prefix("pet ")?;
    let mut request: PetRequest = serde_json::from_str(json).ok()?;
    if request.v != PET_PROTOCOL {
        return None;
    }
    if let PetAction::Say { text } = &mut request.action {
        *text = clean_text(text);
    }
    if let PetAction::Emote { emote } = &request.action {
        if !EMOTES.contains(&emote.as_str()) {
            return None;
        }
    }
    request.pet = request.pet.map(|p| p.chars().take(MAX_PET).collect());
    Some(request)
}

/// What the CLI prints for a reply. Every field goes through [`clean_text`]: the terminal that
/// prints it may be an agent's, and a name must never carry escape sequences into it.
pub fn format_reply(reply: &PetReply) -> String {
    let mut out: Vec<String> = reply
        .pets
        .iter()
        .map(|p| format!("{} {}  ({}, {})", if p.linked { "*" } else { " " }, clean_text(&p.name), clean_text(&p.kind), clean_text(&p.id)))
        .collect();
    let message = clean_text(&reply.message);
    if !message.is_empty() {
        out.push(message);
    }
    out.join("\n")
}

/// At most `cap` events in any `window`: the pet command budget of `ui.sock`.
#[derive(Debug)]
pub struct RateWindow {
    cap: usize,
    window: Duration,
    recent: VecDeque<Instant>,
}

impl RateWindow {
    pub fn new(cap: usize, window: Duration) -> Self {
        Self { cap, window, recent: VecDeque::new() }
    }

    /// Whether one more event at `now` fits; if it does, it is counted.
    pub fn allow(&mut self, now: Instant) -> bool {
        while self.recent.front().is_some_and(|t| now.duration_since(*t) >= self.window) {
            self.recent.pop_front();
        }
        if self.recent.len() >= self.cap {
            return false;
        }
        self.recent.push_back(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_every_command_with_the_session_and_pet() {
        let say = parse_pet_args(&args(&["say", "hola", "mundo", "--pet", "Lola"]), Some("42")).unwrap();
        assert_eq!(say.action, PetAction::Say { text: "hola mundo".into() });
        assert_eq!((say.pet.as_deref(), say.session), (Some("Lola"), Some(42)));
        assert_eq!(parse_pet_args(&args(&["list"]), None).unwrap().action, PetAction::List);
        assert_eq!(parse_pet_args(&args(&["emote", "jump"]), None).unwrap().action, PetAction::Emote { emote: "jump".into() });
        assert_eq!(parse_pet_args(&args(&["link"]), Some("7")).unwrap().action, PetAction::Link);
        assert_eq!(parse_pet_args(&args(&["--pet=Michi", "unlink"]), Some("7")).unwrap().pet.as_deref(), Some("Michi"));
    }

    #[test]
    fn rejects_bad_commands_with_a_message() {
        assert!(parse_pet_args(&args(&[]), None).unwrap_err().contains("usage"));
        assert!(parse_pet_args(&args(&["dance"]), None).unwrap_err().contains("usage"));
        assert!(parse_pet_args(&args(&["say"]), None).is_err());
        assert!(parse_pet_args(&args(&["say", "\u{7}\n"]), None).is_err());
        assert!(parse_pet_args(&args(&["emote", "fly"]), None).unwrap_err().contains("happy"));
        assert!(parse_pet_args(&args(&["link"]), None).unwrap_err().contains("CAPY_SESSION_ID"));
        assert!(parse_pet_args(&args(&["link"]), Some("not a number")).is_err());
        assert!(parse_pet_args(&args(&["list", "--pet"]), None).is_err());
        assert!(parse_pet_args(&args(&["list", "--pet="]), None).is_err());
        assert!(parse_pet_args(&args(&["list", &format!("--pet={}", "n".repeat(65))]), None).is_err());
    }

    #[test]
    fn cleans_and_caps_what_a_pet_says() {
        assert_eq!(clean_text("  a\u{1b}[31m\tb\n\nc  "), "a [31m b c");
        assert_eq!(clean_text(&"x".repeat(500)).chars().count(), MAX_SAY);
        assert_eq!(clean_text(&"ñ".repeat(500)).chars().count(), MAX_SAY);
    }

    #[test]
    fn round_trips_a_request_line_and_rejects_anything_else() {
        let request = parse_pet_args(&args(&["say", "hi"]), Some("3")).unwrap();
        let line = request_line(&request);
        assert!(line.ends_with('\n') && !line.trim_end().contains('\n'));
        assert_eq!(parse_request_line(&line), Some(request));
        assert_eq!(parse_request_line("focus"), None);
        assert_eq!(parse_request_line("pet {"), None);
        assert_eq!(parse_request_line(r#"pet {"v":2,"action":"list","pet":null,"session":null}"#), None);
        assert_eq!(parse_request_line(r#"pet {"v":1,"action":"emote","emote":"fly","pet":null,"session":null}"#), None);
        let long = format!(r#"pet {{"v":1,"action":"say","text":"{}","pet":null,"session":null}}"#, "y".repeat(400));
        assert!(matches!(parse_request_line(&long).unwrap().action, PetAction::Say { text } if text.len() == MAX_SAY));
    }

    #[test]
    fn prints_the_pet_list_marking_the_linked_one() {
        let reply = PetReply {
            ok: true,
            message: String::new(),
            pets: vec![
                PetInfo { id: "a".into(), name: "Lola".into(), kind: "pets/capybara".into(), linked: true },
                PetInfo { id: "b".into(), name: "Michi".into(), kind: "pets/cat-black".into(), linked: false },
            ],
        };
        assert_eq!(format_reply(&reply), "* Lola  (pets/capybara, a)\n  Michi  (pets/cat-black, b)");
        let evil = PetReply { ok: false, message: "no\u{1b}]0;pwned\u{7}".into(), pets: vec![PetInfo { id: "x".into(), name: "a\u{1b}[2Jb".into(), kind: "k".into(), linked: false }] };
        assert!(!format_reply(&evil).chars().any(|c| c.is_control() && c != '\n'));
    }

    #[test]
    fn caps_pet_commands_per_window() {
        let mut rate = RateWindow::new(2, Duration::from_secs(1));
        let t = Instant::now();
        assert!(rate.allow(t) && rate.allow(t));
        assert!(!rate.allow(t + Duration::from_millis(500)));
        assert!(rate.allow(t + Duration::from_secs(1)));
    }
}
