//! `capy ui …` and `capy mcp`: lets scripts and agents see and control the running window. Every
//! command is an entry of `assets/control/commands.json`; the command line, its help, the
//! validation and the MCP tools all come from it. A request travels as one `ctl <json>` line over
//! `ui.sock` and the window answers it (`app/src/control/handlers.js`).

pub mod asker;
pub mod board;
mod caller;
mod held;
pub mod shelf;
pub mod connect;
pub mod mcp;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

pub use held::{hold, read_held, receive_start, send_start};
pub use caller::{is_from_service, session_of, SHARED_HINT};

/// Version of the request line; both ends must match.
pub const CONTROL_PROTOCOL: u32 = 1;
/// Longest request line, in bytes. The limit of each argument is the one that counts.
pub const MAX_REQUEST: usize = 2 * 1024 * 1024;
const MAX_TEXT: usize = 500;
const MAX_ITEMS: usize = 200;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Catalog {
    pub version: u32,
    pub instructions: String,
    pub commands: Vec<Command>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Command {
    pub name: String,
    pub description: String,
    pub read_only: bool,
    /// Only for the Space of the terminal it is run in: `--space` is refused.
    #[serde(default)]
    pub own_space: bool,
    pub args: Vec<Arg>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Arg {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub description: String,
    #[serde(default)]
    pub positional: bool,
    #[serde(default)]
    pub required: bool,
    /// A list: repeated words on the command line, an array elsewhere.
    #[serde(default)]
    pub many: bool,
    #[serde(default)]
    pub choices: Vec<String>,
    pub min: Option<i64>,
    /// The highest number, or the most characters.
    pub max: Option<i64>,
    /// The most bytes of a text of several lines, instead of `max`.
    pub max_bytes: Option<usize>,
    /// The most values of a list.
    pub max_items: Option<usize>,
}

impl Arg {
    fn most_items(&self) -> usize {
        self.max_items.unwrap_or(MAX_ITEMS)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// An existing regular file.
    File,
    /// An existing folder.
    Folder,
    /// Any path, existing or not.
    Path,
    /// One line of plain text.
    Text,
    /// Plain text of several lines.
    Lines,
    Integer,
    Boolean,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub v: u32,
    pub command: String,
    #[serde(default)]
    pub args: Map<String, Value>,
    /// Space to act on (`--space`): its name or id.
    #[serde(default)]
    pub space: Option<String>,
    /// Folder the caller runs in; finds its Space when its terminal is unknown.
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    /// Code of an invited guest, when the caller acts as one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    /// The answer as text for a person or an agent.
    #[serde(default)]
    pub message: String,
    /// The same answer as data.
    #[serde(default)]
    pub data: Value,
}

impl Reply {
    pub fn refused(message: impl Into<String>) -> Self {
        Self { ok: false, message: message.into(), data: Value::Null }
    }
}

/// The JPEG of a reply that is a picture, in base64.
fn picture(reply: &Reply) -> Option<&str> {
    reply.data.get("image")?.as_str()
}

/// Writes the picture of a reply in a new private file, for a command line, and gives its path.
pub fn save_picture(reply: &Reply) -> Option<Result<PathBuf, String>> {
    use base64::Engine;
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let image = picture(reply)?;
    let write = || -> Result<PathBuf, String> {
        let bytes = base64::engine::general_purpose::STANDARD.decode(image).map_err(|e| e.to_string())?;
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!("capy-page-{}-{at}.jpg", std::process::id()));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        Ok(path)
    };
    Some(write())
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| serde_json::from_str(include_str!("../../../../assets/control/commands.json")).expect("bundled command catalogue"))
}

pub fn find(name: &str) -> Option<&'static Command> {
    catalog().commands.iter().find(|command| command.name == name)
}

/// What a `capy ui` command line asks for.
#[derive(Debug, PartialEq)]
pub enum Parsed {
    Help(String),
    Send { request: Request, json: bool },
}

/// `capy ui` arguments (after `ui`) → a request with absolute paths, or an error to print. `input` is
/// read only for a text of several lines given as `-`.
pub fn parse_args(args: &[String], cwd: &Path, input: impl Read) -> Result<Parsed, String> {
    let Some((name, rest)) = args.split_first() else {
        return Ok(Parsed::Help(usage()));
    };
    if matches!(name.as_str(), "--help" | "-h" | "help") {
        return Ok(Parsed::Help(usage()));
    }
    let command = find(name).ok_or_else(|| format!("unknown command {name}\n\n{}", usage()))?;
    let (mut found, mut words) = (Map::new(), Vec::new());
    let (mut json, mut space, mut guest, mut literal) = (false, None, None, false);
    let mut it = rest.iter();
    while let Some(word) = it.next() {
        let Some(flag) = word.strip_prefix("--").filter(|_| !literal) else {
            words.push(word.clone());
            continue;
        };
        if flag.is_empty() {
            literal = true;
            continue;
        }
        let (flag, inline) = flag.split_once('=').map_or((flag, None), |(f, v)| (f, Some(v.to_string())));
        let mut value = || inline.clone().or_else(|| it.next().cloned()).ok_or(format!("--{flag} needs a value"));
        match flag {
            "help" => return Ok(Parsed::Help(command_usage(command))),
            "json" => json = true,
            "space" => space = Some(check_space(&value()?)?),
            "as" => {
                if !accepts_guest(command) {
                    return Err(format!("{} does not take --as", command.name));
                }
                guest = Some(check_code(&value()?)?);
            }
            _ => {
                let arg = command.args.iter().find(|a| a.name == flag && !a.positional);
                let arg = arg.ok_or_else(|| format!("unknown option --{flag}\n\n{}", command_usage(command)))?;
                let parsed = if arg.kind == Kind::Boolean { Value::Bool(true) } else { word_value(arg, &value()?)? };
                match found.get_mut(&arg.name).and_then(Value::as_array_mut) {
                    Some(list) => list.push(parsed),
                    None => drop(found.insert(arg.name.clone(), if arg.many { json!([parsed]) } else { parsed })),
                }
            }
        }
    }
    take_positionals(command, words, cwd, &mut found)?;
    read_input(command, input, &mut found)?;
    let args = validate(command, found, cwd).map_err(|e| format!("{e}\n\n{}", command_usage(command)))?;
    check_target(command, space.as_deref())?;
    let request = Request { v: CONTROL_PROTOCOL, command: command.name.clone(), args, space, cwd: Some(cwd.to_path_buf()), guest };
    Ok(Parsed::Send { request, json })
}

/// Gives the request the code of the variable `CAPY_INVITE`, where the command accepts a guest.
pub fn with_invite(mut request: Request, invite: Option<String>) -> Request {
    let allows = find(&request.command).is_some_and(accepts_guest);
    if !allows || request.guest.is_some() {
        return request;
    }
    if let Some(code) = invite.filter(|code| !code.trim().is_empty()) {
        request.guest = Some(code);
    }
    request
}

/// Linux refuses an argument of 128 KB, so a long text comes through the standard input.
fn read_input(command: &Command, input: impl Read, found: &mut Map<String, Value>) -> Result<(), String> {
    let mut dashes = command.args.iter().filter(|a| a.kind == Kind::Lines && found.get(&a.name).is_some_and(|v| v == "-"));
    let Some(arg) = dashes.next() else { return Ok(()) };
    if dashes.next().is_some() {
        return Err("only one argument can be read from the standard input".into());
    }
    let mut bytes = Vec::new();
    input.take(MAX_REQUEST as u64).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "the standard input is not UTF-8 text")?;
    found.insert(arg.name.clone(), text.strip_suffix("\r\n").or(text.strip_suffix('\n')).unwrap_or(&text).into());
    Ok(())
}

fn word_value(arg: &Arg, word: &str) -> Result<Value, String> {
    if arg.kind != Kind::Integer {
        return Ok(word.into());
    }
    word.parse::<i64>().map(Value::from).map_err(|_| format!("{} needs a whole number", arg.name))
}

fn take_positionals(command: &Command, words: Vec<String>, cwd: &Path, found: &mut Map<String, Value>) -> Result<(), String> {
    let mut words = words.into_iter().peekable();
    let positionals: Vec<&Arg> = command.args.iter().filter(|a| a.positional).collect();
    for (index, arg) in positionals.iter().enumerate() {
        if words.peek().is_none() {
            break;
        }
        if arg.many {
            found.insert(arg.name.clone(), words.by_ref().map(Value::from).collect());
        } else if arg.kind == Kind::Text && index + 1 == positionals.len() && arg.choices.is_empty() {
            // The last text takes the remaining words, so a sentence needs no quotes.
            found.insert(arg.name.clone(), words.by_ref().collect::<Vec<_>>().join(" ").into());
        } else if let Some(word) = words.next() {
            let (word, position) = if arg.kind == Kind::File { split_position(command, &word, cwd) } else { (word, vec![]) };
            found.insert(arg.name.clone(), word_value(arg, &word)?);
            for (name, number) in position {
                found.entry(name).or_insert(number.into());
            }
        }
    }
    match words.next() {
        Some(extra) => Err(format!("unexpected argument {extra}\n\n{}", command_usage(command))),
        None => Ok(()),
    }
}

/// `file.rs:20:3` or `file.rs:20-35` → the file and its position, unless a file has that very name.
fn split_position(command: &Command, word: &str, cwd: &Path) -> (String, Vec<(&'static str, i64)>) {
    let whole = (word.to_string(), vec![]);
    if !command.args.iter().any(|a| a.name == "line") || cwd.join(word).exists() {
        return whole;
    }
    let number = |text: &str| text.parse::<i64>().ok().filter(|n| *n > 0);
    let Some((head, last)) = word.rsplit_once(':') else { return whole };
    if let Some((line, end)) = last.split_once('-').and_then(|(l, e)| Some((number(l)?, number(e)?))) {
        return (head.into(), vec![("line", line), ("end", end)]);
    }
    let Some(last) = number(last) else { return whole };
    match head.rsplit_once(':').and_then(|(h, l)| Some((h, number(l)?))) {
        Some((file, line)) => (file.into(), vec![("line", line), ("column", last)]),
        None => (head.into(), vec![("line", last)]),
    }
}

/// Checks the arguments of a command and returns them clean, with absolute paths.
pub fn validate(command: &Command, mut args: Map<String, Value>, cwd: &Path) -> Result<Map<String, Value>, String> {
    let mut clean = Map::new();
    for arg in &command.args {
        let value = match args.remove(&arg.name) {
            None | Some(Value::Null) if arg.required => return Err(format!("{} needs {}", command.name, arg.name)),
            None | Some(Value::Null) => continue,
            Some(value) => value,
        };
        let value = if !arg.many {
            check(arg, &value, cwd)?
        } else {
            let items = value.as_array().ok_or_else(|| format!("{} must be a list", arg.name))?;
            let most = arg.most_items();
            if items.len() > most || (arg.required && items.is_empty()) {
                return Err(format!("{} takes 1 to {most} values", arg.name));
            }
            items.iter().map(|item| check(arg, item, cwd)).collect::<Result<Vec<_>, _>>()?.into()
        };
        clean.insert(arg.name.clone(), value);
    }
    match args.keys().next() {
        Some(unknown) => Err(format!("{} has no argument {}", command.name, short(unknown))),
        None => Ok(clean),
    }
}

fn check(arg: &Arg, value: &Value, cwd: &Path) -> Result<Value, String> {
    let name = &arg.name;
    match arg.kind {
        Kind::Boolean => value.as_bool().map(Value::from).ok_or_else(|| format!("{name} must be true or false")),
        Kind::Integer => {
            let number = value.as_i64().ok_or_else(|| format!("{name} must be a whole number"))?;
            let (min, max) = (arg.min.unwrap_or(i64::MIN), arg.max.unwrap_or(i64::MAX));
            if number < min || number > max {
                return Err(format!("{name} must be between {min} and {max}"));
            }
            Ok(number.into())
        }
        // A model may send `50` where `"50"` is expected.
        Kind::Text => match value {
            Value::Number(number) => check_text(arg, &number.to_string()),
            _ => check_text(arg, value.as_str().ok_or_else(|| format!("{name} must be text"))?),
        },
        Kind::Lines => check_lines(arg, value.as_str().ok_or_else(|| format!("{name} must be text"))?),
        Kind::File | Kind::Folder | Kind::Path => check_path(arg, value.as_str().ok_or_else(|| format!("{name} must be a path"))?, cwd),
    }
}

fn check_lines(arg: &Arg, text: &str) -> Result<Value, String> {
    let name = &arg.name;
    // The mark some programs put at the start of a file.
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    if seen(&text) != *text || text.chars().any(|c| is_unsafe(c) && !matches!(c, '\n' | '\t')) {
        return Err(format!("{name} must be plain text without control or invisible characters"));
    }
    let (length, max, unit) = match arg.max_bytes {
        Some(max) => (text.len(), max, "bytes"),
        None => (text.chars().count(), arg.max.map_or(MAX_TEXT, |max| max as usize), "characters"),
    };
    if text.trim().is_empty() || length > max {
        return Err(format!("{name} needs 1 to {max} {unit}"));
    }
    Ok(text.into())
}

/// `text` as one bracketed paste for a terminal. Without control characters it can neither end the
/// paste early nor press a key.
pub fn paste_of(text: &str) -> String {
    format!("\x1b[200~{}\x1b[201~", plain(text).replace('\n', "\r"))
}

/// `text` without what a terminal would obey or a person would not see.
pub fn plain(text: &str) -> String {
    seen(&text.replace("\r\n", "\n")).chars().filter(|&c| !is_unsafe(c) || matches!(c, '\n' | '\t')).collect()
}

fn check_text(arg: &Arg, text: &str) -> Result<Value, String> {
    let name = &arg.name;
    if seen(text) != *text || text.chars().any(is_unsafe) {
        return Err(format!("{name} must be one line without control or invisible characters"));
    }
    let text = text.trim();
    let max = arg.max.map_or(MAX_TEXT, |max| max as usize);
    if text.is_empty() || text.chars().count() > max {
        return Err(format!("{name} needs 1 to {max} characters"));
    }
    if !arg.choices.is_empty() && !arg.choices.iter().any(|choice| choice == text) {
        return Err(format!("{name} needs one of: {}", arg.choices.join(", ")));
    }
    Ok(text.into())
}

/// Control characters, and the invisible ones that reorder or break the line they are shown in.
/// A wrong Space is refused, never ignored: the request would act somewhere else.
fn check_space(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 256 || name.chars().any(is_unsafe) {
        return Err("space must be the name or id of a Space".into());
    }
    Ok(name.to_string())
}

/// An agent must not read or write what another Space keeps.
fn check_target(command: &Command, space: Option<&str>) -> Result<(), String> {
    if command.own_space && space.is_some() {
        return Err(format!("{} is only about the Space of this terminal: it takes no space", command.name));
    }
    Ok(())
}

fn accepts_guest(command: &Command) -> bool {
    command.own_space && command.name != "invite"
}

fn check_code(code: &str) -> Result<String, String> {
    if seen(code) != code || code.chars().any(is_unsafe) {
        return Err("as must be one line without control or invisible characters".into());
    }
    let code = code.trim();
    if code.is_empty() || code.chars().count() > 100 {
        return Err("as needs 1 to 100 characters".into());
    }
    Ok(code.into())
}

fn check_guest(command: &Command, guest: Option<String>) -> Result<Option<String>, String> {
    let Some(code) = guest else { return Ok(None) };
    if !accepts_guest(command) {
        return Err(format!("{} does not take --as", command.name));
    }
    Ok(Some(check_code(&code)?))
}

pub(crate) fn is_unsafe(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Characters that are not seen but an agent reads: a question could carry an order the user sends
/// back without knowing. For the joiners and selectors, see [`seen`].
pub(crate) fn is_hidden(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2060}'..='\u{2065}' | '\u{206a}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fe00}'..='\u{fe0d}' | '\u{fff0}'..='\u{fffb}' | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// `text` without what the user cannot see. A joiner or a selector stays where emoji and scripts
/// use it: one after a character of theirs, or of a keycap.
fn seen(text: &str) -> String {
    let is_joiner = |c| matches!(c, '\u{200c}' | '\u{200d}');
    let is_selector = |c| matches!(c, '\u{fe0e}' | '\u{fe0f}');
    let mut before = ' ';
    let mut stays = |c: char| {
        let stays = match c {
            _ if is_joiner(c) => !before.is_ascii() && !is_joiner(before),
            _ if is_selector(c) => !is_joiner(before) && !is_selector(before) && (!before.is_ascii() || matches!(before, '0'..='9' | '#' | '*')),
            _ => !is_hidden(c),
        };
        if stays {
            before = c;
        }
        stays
    };
    text.chars().filter(|&c| stays(c)).collect()
}

fn check_path(arg: &Arg, text: &str, cwd: &Path) -> Result<Value, String> {
    if text.is_empty() || text.len() > libc::PATH_MAX as usize || text.chars().any(is_unsafe) {
        return Err(format!("{} is not a usable path", arg.name));
    }
    let path = normalize(&cwd.join(text));
    let shown = path.display();
    let kind = std::fs::metadata(&path).ok().map(|meta| meta.file_type());
    match arg.kind {
        Kind::File if !kind.is_some_and(|k| k.is_file()) => Err(format!("{shown} is not a file")),
        Kind::Folder if !kind.is_some_and(|k| k.is_dir()) => Err(format!("{shown} is not a folder")),
        _ => Ok(path.to_string_lossy().into()),
    }
}

/// Resolves `.` and `..` by name, as the shell does; links stay as the user wrote them.
fn normalize(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => drop(clean.pop()),
            other => clean.push(other),
        }
    }
    clean
}

/// The repository around a request's file, its `repo` or the caller's folder.
pub fn repo_of(request: &Request) -> Option<PathBuf> {
    let named = ["path", "repo"].iter().find_map(|name| request.args.get(*name)?.as_str()).map(PathBuf::from);
    let start = named.or_else(|| request.cwd.clone())?;
    start.ancestors().find(|dir| dir.join(".git").exists()).map(Path::to_path_buf)
}

pub fn request_line(request: &Request) -> String {
    format!("ctl {}\n", serde_json::to_string(request).unwrap_or_default())
}

/// A name to repeat in an error: whatever the caller sent, the reply stays small.
fn short(name: &str) -> String {
    name.chars().take(60).collect()
}

/// A `ctl` line from `ui.sock` → its request, checked again because any program can write one.
pub fn parse_request_line(line: &str) -> Result<Request, String> {
    if line.len() > MAX_REQUEST {
        return Err(format!("the request is larger than {} KB", MAX_REQUEST / 1024));
    }
    let json = line.trim_end().strip_prefix("ctl ").ok_or("unknown request")?;
    #[derive(serde::Deserialize)]
    struct Version {
        v: u32,
    }
    // A long list takes many times its size once read, so only one is read at a time.
    static READING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = READING.lock().unwrap_or_else(|e| e.into_inner());
    if !serde_json::from_str::<Version>(json).is_ok_and(|version| version.v == CONTROL_PROTOCOL) {
        return Err("this command and the open capy window are from different versions; restart capy".into());
    }
    let mut request: Request = serde_json::from_str(json).map_err(|_| "invalid request")?;
    let command = find(&request.command).ok_or_else(|| format!("unknown command {}", short(&request.command)))?;
    // Only absolute paths: this process runs in another folder than the caller.
    request.cwd = request.cwd.filter(|cwd| cwd.is_absolute());
    request.space = request.space.as_deref().map(check_space).transpose()?;
    check_target(command, request.space.as_deref())?;
    request.guest = check_guest(command, request.guest.take())?;
    request.args = validate(command, request.args, request.cwd.as_deref().unwrap_or(Path::new("/")))?;
    Ok(request)
}

/// The JSON Schema of a command's arguments, for MCP.
pub fn schema(command: &Command) -> Value {
    let mut properties = Map::new();
    for arg in &command.args {
        let mut item = match arg.kind {
            Kind::Boolean => json!({ "type": "boolean" }),
            Kind::Integer => json!({ "type": "integer", "minimum": arg.min, "maximum": arg.max }),
            _ => json!({ "type": "string" }),
        };
        if let Value::Object(fields) = &mut item {
            fields.retain(|_, value| !value.is_null());
            if !arg.choices.is_empty() {
                fields.insert("enum".into(), json!(arg.choices));
            }
        }
        let mut property = if arg.many { json!({ "type": "array", "items": item, "maxItems": arg.most_items() }) } else { item };
        property["description"] = arg.description.clone().into();
        properties.insert(arg.name.clone(), property);
    }
    if !command.own_space {
        properties.insert("space".into(), json!({ "type": "string", "description": "Another Space, by name or id. Default: the one this agent runs in." }));
    }
    if accepts_guest(command) {
        properties.insert("as".into(), json!({ "type": "string", "maxLength": 100, "description": "Code of an invited guest, from invite. It acts in the Space of the terminal that invited it." }));
    }
    let required: Vec<&str> = command.args.iter().filter(|a| a.required).map(|a| a.name.as_str()).collect();
    let mut schema = json!({ "type": "object", "properties": properties, "additionalProperties": false });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}

fn placeholder(arg: &Arg) -> String {
    if !arg.choices.is_empty() {
        return arg.choices.join("|");
    }
    let dots = if arg.many { "…" } else { "" };
    format!("<{}>{dots}", arg.name)
}

fn signature(command: &Command) -> String {
    let position = if command.args.iter().any(|a| a.name == "line") { "[:line[:column] | :line-end]" } else { "" };
    let mut text = command.name.clone();
    for arg in &command.args {
        let part = match (arg.positional, arg.kind) {
            (true, Kind::File) => format!("{}{position}", placeholder(arg)),
            (true, _) => placeholder(arg),
            (false, Kind::Boolean) => format!("--{}", arg.name),
            (false, _) => format!("--{} {}", arg.name, placeholder(arg)),
        };
        text += &if arg.required { format!(" {part}") } else { format!(" [{part}]") };
    }
    if accepts_guest(command) {
        text += " [--as <code>]";
    }
    text
}

pub fn usage() -> String {
    let commands: String = catalog().commands.iter().map(|c| format!("  {}\n      {}\n", signature(c), c.description)).collect();
    format!(
        "usage: capy ui <command> [options]\n\n{commands}\nOptions of every command:\n  --space <name|id>  act on another Space (default: the one of this terminal or folder; not for the memory of the Space)\n  --as <code>        act as an invited guest (only for the memory and bus commands, not invite)\n  --json             print the answer as JSON\n  --help             show the options of a command\n\nA text of several lines given as - is read from the standard input. For a text that is only a dash: printf -- - | capy ui …\n\nExit code: 0 done, 1 refused or capy is not open, 2 wrong usage. The memory and the messages of the agents work with the window of capy closed."
    )
}

fn command_usage(command: &Command) -> String {
    let options: String = command.args.iter().map(|a| format!("  {:<10} {}\n", a.name, a.description)).collect();
    let input = if command.args.iter().any(|a| a.kind == Kind::Lines) { "\nGive - to read the text from the standard input. For a text that is only a dash: printf -- - | capy ui …" } else { "" };
    let space = if command.own_space { "" } else { " [--space <name|id>]" };
    format!("usage: capy ui {}{space} [--json]\n\n{}\n\n{options}{input}", signature(command), command.description).trim_end().to_string()
}
