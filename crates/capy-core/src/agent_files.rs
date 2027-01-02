//! Skills and subagents found in the folders agents read, both in a Space and in the home of the
//! machine.

mod plugins;
mod toml;

use crate::control::{is_hidden, is_unsafe};
use capy_agents::{catalog, Agent, SubagentFolders, SubagentFormat};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_READ_BYTES: u64 = 16 * 1024;
const MAX_FILES_PER_FOLDER: usize = 500;
/// Looked at in one folder, whatever they are; shared with the folders inside an agents folder.
const MAX_ENTRIES_PER_FOLDER: usize = 5000;
const MAX_NESTED_AGENT_FOLDERS: usize = 4;
const MAX_TEXT_CHARS: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Skill,
    Agent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Space,
    User,
    /// It comes with an agent or with one of its plugins.
    Bundled,
}

/// An agent that reads a file, and the folder where it finds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reader {
    /// Its id in the catalogue.
    pub agent: String,
    /// As the user writes it: `.claude/skills` in the Space, `~/.claude/skills` in the home; for a plugin, its name.
    pub folder: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentFile {
    pub kind: Kind,
    pub scope: Scope,
    pub name: String,
    pub description: String,
    pub path: String,
    pub readers: Vec<Reader>,
}

/// How the files of a folder are found and read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// `<name>/SKILL.md`.
    Skill,
    /// `<name>.md`, also in the folders inside.
    NestedMarkdown,
    /// `<name>.md` or `<name>/agent.md`.
    Markdown,
    /// `<name>.toml`.
    Toml,
}

impl Rule {
    fn of_subagents(folders: &SubagentFolders) -> Self {
        match folders.format {
            SubagentFormat::Toml => Self::Toml,
            SubagentFormat::Markdown if folders.nested => Self::NestedMarkdown,
            SubagentFormat::Markdown => Self::Markdown,
        }
    }

    fn kind(self) -> Kind {
        match self {
            Self::Skill => Kind::Skill,
            _ => Kind::Agent,
        }
    }

    /// The file that an entry of the folder stands for, and its name if it does not tell one.
    fn candidate(self, entry: &Path, name: &str) -> Option<(PathBuf, String)> {
        let extension = match self {
            Self::Skill => return Some((entry.join("SKILL.md"), name.to_owned())),
            Self::Toml => ".toml",
            Self::Markdown | Self::NestedMarkdown => ".md",
        };
        if let Some(stem) = name.strip_suffix(extension).filter(|stem| !stem.is_empty()) {
            return Some((entry.to_owned(), stem.to_owned()));
        }
        (self == Self::Markdown).then(|| (entry.join("agent.md"), name.to_owned()))
    }
}

/// A folder to look at, with the agents that read it. Their number keeps the order of the catalogue.
struct Folder {
    scope: Scope,
    rule: Rule,
    dir: PathBuf,
    shown: String,
    readers: Vec<(usize, Reader)>,
}

impl Folder {
    fn new(scope: Scope, rule: Rule, dir: PathBuf, shown: String) -> Self {
        Self { scope, rule, dir, shown, readers: Vec::new() }
    }

    /// Its path is the one shown of a file that is also linked from other folders.
    fn is_shared(&self) -> bool {
        self.shown.trim_start_matches("~/").starts_with(".agents/")
    }
}

pub fn list(root: &Path, home: &Path) -> Vec<AgentFile> {
    let mut found = Found::default();
    for folder in folders_to_read(root, home) {
        found.read_folder(&folder);
    }
    found.into_files()
}

/// Each folder once, although several agents read it.
fn folders_to_read(root: &Path, home: &Path) -> Vec<Folder> {
    let mut out: Vec<Folder> = Vec::new();
    let all = catalog().iter().flat_map(|agent| folders_of(agent, root, home).into_iter().map(move |folder| (agent, folder)));
    for (order, (agent, folder)) in all.enumerate() {
        let reader = (order, Reader { agent: agent.id.clone(), folder: folder.shown.clone() });
        let same = |other: &&mut Folder| other.scope == folder.scope && other.rule == folder.rule && other.dir == folder.dir;
        match out.iter_mut().find(same) {
            Some(other) => other.readers.push(reader),
            None => out.push(Folder { readers: vec![reader], ..folder }),
        }
    }
    out.sort_by_key(|folder| (folder.scope, !folder.is_shared()));
    out
}

fn folders_of(agent: &Agent, root: &Path, home: &Path) -> Vec<Folder> {
    let files = &agent.files;
    let subagents = Rule::of_subagents(&files.agents);
    let in_space = |rule: Rule, folder: &String| Folder::new(Scope::Space, rule, root.join(folder), folder.clone());
    let in_home = |scope: Scope, rule: Rule, folder: &String| Folder::new(scope, rule, home.join(folder), format!("~/{folder}"));

    let mut out: Vec<Folder> = files.skills.project.iter().map(|folder| in_space(Rule::Skill, folder)).collect();
    out.extend(files.agents.project.iter().map(|folder| in_space(subagents, folder)));
    // Without a known home, its folders would be looked for in the current one.
    if !home.is_absolute() {
        return out;
    }
    let is_space_home = same_dir(root, home);
    let of_user = |rule: Rule, folder: &String| if is_space_home { in_space(rule, folder) } else { in_home(Scope::User, rule, folder) };
    out.extend(files.skills.home.iter().map(|folder| of_user(Rule::Skill, folder)));
    out.extend(files.agents.home.iter().map(|folder| of_user(subagents, folder)));
    out.extend(files.bundled_skills.iter().map(|folder| in_home(Scope::Bundled, Rule::Skill, folder)));
    for plugin in files.plugins.iter().flat_map(|list| plugins::enabled_plugins(home, root, list)) {
        let in_plugin = |rule: Rule, folder: &str| Folder::new(Scope::Bundled, rule, plugin.install_path.join(folder), plugin.name.clone());
        out.extend([in_plugin(Rule::Skill, "skills"), in_plugin(subagents, "agents")]);
    }
    out
}

fn same_dir(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// What is left to look at in a folder, with the ones inside.
struct Budget {
    entries: usize,
    files: usize,
}

#[derive(Default)]
struct Found {
    files: Vec<(AgentFile, Vec<(usize, Reader)>)>,
    by_real_path: HashMap<PathBuf, usize>,
}

impl Found {
    fn read_folder(&mut self, folder: &Folder) {
        let mut budget = Budget { entries: MAX_ENTRIES_PER_FOLDER, files: MAX_FILES_PER_FOLDER };
        let depth = if folder.rule == Rule::NestedMarkdown { MAX_NESTED_AGENT_FOLDERS } else { 0 };
        self.read_dir(folder, &folder.dir, depth, &mut budget);
    }

    fn read_dir(&mut self, folder: &Folder, dir: &Path, depth: usize, budget: &mut Budget) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().take(budget.entries).collect();
        budget.entries -= entries.len();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            if budget.files == 0 {
                return;
            }
            let Some(name) = entry.file_name().to_str().filter(|name| !name.starts_with('.')).map(str::to_owned) else {
                continue;
            };
            // Not through links: one could bring every Markdown file of a project.
            if depth > 0 && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                self.read_dir(folder, &entry.path(), depth - 1, budget);
                continue;
            }
            let Some((path, fallback)) = folder.rule.candidate(&entry.path(), &name) else {
                continue;
            };
            if std::fs::metadata(&path).is_ok_and(|meta| meta.is_file()) {
                budget.files -= 1;
                self.add(folder, &path, &fallback);
            }
        }
    }

    fn add(&mut self, folder: &Folder, path: &Path, fallback: &str) {
        let Ok(real) = std::fs::canonicalize(path) else {
            return;
        };
        if let Some(&at) = self.by_real_path.get(&real) {
            self.files[at].1.extend(folder.readers.iter().cloned());
            return;
        }
        let (name, description) = read_identity(path, fallback, folder.rule);
        let file = AgentFile {
            kind: folder.rule.kind(),
            scope: folder.scope,
            name,
            description,
            path: path.to_string_lossy().into_owned(),
            readers: Vec::new(),
        };
        self.by_real_path.insert(real, self.files.len());
        self.files.push((file, folder.readers.clone()));
    }

    fn into_files(self) -> Vec<AgentFile> {
        let mut out: Vec<AgentFile> = self.files.into_iter().map(|(file, readers)| AgentFile { readers: in_order(readers), ..file }).collect();
        out.sort_by_cached_key(|file| (file.scope, file.kind, file.name.to_lowercase(), file.path.clone()));
        out
    }
}

fn in_order(mut readers: Vec<(usize, Reader)>) -> Vec<Reader> {
    readers.sort_by_key(|(order, _)| *order);
    let mut out: Vec<Reader> = Vec::new();
    for (_, reader) in readers {
        if !out.contains(&reader) {
            out.push(reader);
        }
    }
    out
}

fn read_identity(path: &Path, fallback: &str, rule: Rule) -> (String, String) {
    let Some(text) = read_head(path) else {
        return (one_line(fallback), String::new());
    };
    let (meta_name, meta_description) = match rule {
        Rule::Toml => toml::parse_head(&text),
        _ => parse_front_matter(&text),
    };
    let name = meta_name.map(|name| one_line(&name)).filter(|name| !name.is_empty()).unwrap_or_else(|| one_line(fallback));
    let description = one_line(meta_description.as_deref().unwrap_or_default());
    (name, description)
}

/// Reads at most `max_bytes` bytes, refusing anything that is not a regular file.
fn read_regular(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    // Without waiting: it can become a pipe after it was looked at.
    let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(max_bytes).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Reads at most `MAX_READ_BYTES` bytes, refusing anything that is not a regular file and
/// returning `None` when the bytes are not UTF-8.
fn read_head(path: &Path) -> Option<String> {
    let bytes = read_regular(path, MAX_READ_BYTES)?;
    decode_utf8(&bytes)
}

fn decode_utf8(bytes: &[u8]) -> Option<String> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text.to_owned()),
        Err(error) if error.error_len().is_none() => std::str::from_utf8(&bytes[..error.valid_up_to()]).ok().map(str::to_owned),
        Err(_) => None,
    }
}

fn parse_front_matter(text: &str) -> (Option<String>, Option<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    if lines.first().map(|line| line.trim_end()) != Some("---") {
        return (None, None);
    }
    let end = match lines.iter().skip(1).position(|line| line.trim_end() == "---") {
        Some(at) => at + 1,
        // Only the head of the file was read, and the end is further.
        None if text.len() + 8 >= MAX_READ_BYTES as usize => lines.len(),
        None => return (None, None),
    };
    let body = &lines[1..end];
    let mut name = None;
    let mut description = None;
    let mut i = 0;
    while i < body.len() {
        let line = body[i];
        if line.is_empty() || line.starts_with([' ', '\t']) {
            i += 1;
            continue;
        }
        let Some(colon) = line.find(':') else {
            i += 1;
            continue;
        };
        let key = line[..colon].trim().trim_matches(['"', '\'']);
        let slot = match key {
            "name" => &mut name,
            "description" => &mut description,
            _ => {
                i += 1;
                continue;
            }
        };
        let rest = line[colon + 1..].trim_start();
        let (value, next) = read_scalar(rest, body, i + 1);
        *slot = Some(value);
        i = next;
    }
    (name, description)
}

fn read_scalar(rest: &str, body: &[&str], next: usize) -> (String, usize) {
    let (parts, after) = collect_indented(body, next);
    if is_block_indicator(without_comment(rest)) {
        return (parts.join(" "), after);
    }
    let value = [&[without_comment(rest).to_owned()], parts.as_slice()].concat().join(" ");
    let value = without_comment(&value);
    (unquote_double(value).or_else(|| unquote_single(value)).unwrap_or_else(|| value.to_owned()), after)
}

/// Where the quotes that open `value` close.
fn closing_quote(value: &str) -> Option<usize> {
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let mut chars = value.char_indices().skip(1).peekable();
    while let Some((at, c)) = chars.next() {
        let is_escaped = (c == '\\' && quote == '"') || (c == quote && quote == '\'' && chars.peek().is_some_and(|(_, next)| *next == quote));
        if is_escaped {
            chars.next();
        } else if c == quote {
            return Some(at);
        }
    }
    None
}

/// A comment starts with ` # `, after the closing quote if the value has quotes. Stricter than YAML: many
/// descriptions say things like `see #12`.
fn without_comment(value: &str) -> &str {
    let value = value.trim();
    if value.starts_with("# ") {
        return "";
    }
    let from = closing_quote(value).unwrap_or(0);
    let end = value[from..].find(" # ").map_or(value.len(), |at| from + at);
    value[..end].trim_end()
}

fn is_block_indicator(rest: &str) -> bool {
    let mut chars = rest.chars();
    matches!(chars.next(), Some('>' | '|')) && chars.all(|c| matches!(c, '-' | '+' | '0'..='9'))
}

fn collect_indented(body: &[&str], start: usize) -> (Vec<String>, usize) {
    let mut parts = Vec::new();
    let mut i = start;
    while i < body.len() {
        let line = body[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        if line.starts_with([' ', '\t']) {
            parts.push(line.trim().to_owned());
            i += 1;
        } else {
            break;
        }
    }
    (parts, i)
}

fn unquote_double(text: &str) -> Option<String> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'r' | 't') => out.push(' '),
            Some(kind @ ('x' | 'u' | 'U')) => {
                let digits = match kind { 'x' => 2, 'u' => 4, _ => 8 };
                let code: String = chars.clone().take(digits).take_while(char::is_ascii_hexdigit).collect();
                if code.len() == digits {
                    chars.by_ref().take(digits).for_each(drop);
                    out.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                } else {
                    out.push(kind);
                }
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    Some(out)
}

fn unquote_single(text: &str) -> Option<String> {
    let inner = text.strip_prefix('\'')?.strip_suffix('\'')?;
    let mut out = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' && chars.peek() == Some(&'\'') {
            chars.next();
        }
        out.push(c);
    }
    Some(out)
}

fn one_line(text: &str) -> String {
    let shown: String = text.chars().filter(|c| c.is_whitespace() || !(is_unsafe(*c) || is_hidden(*c))).collect();
    shown.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_value_can_go_on_in_other_lines() {
        let text = "---\nname: \"two\n  words\"\ndescription: 'it''s\n  long'\nmodel: x\n---\n";
        assert_eq!(parse_front_matter(text), (Some("two words".into()), Some("it's long".into())));
    }

    #[test]
    fn values_as_yaml_writes_them() {
        for (written, read) in [
            ("\n  \"hi\"", "hi"),
            (" >- # folded\n  one\n  two", "one two"),
            (" \"\\u0041 #1\" # note", "A #1"),
            (" plain # note", "plain"),
            (" \"say \\\" # hi\" # note", "say \" # hi"),
            (" 'a '' # b'", "a ' # b"),
            (" # note\n  text", "text"),
            (" \"\\user\"", "user"),
            (" C# and #1", "C# and #1"),
            (" a\u{202e}b\u{1b}c", "abc"),
        ] {
            let text = format!("---\n\"description\":{written}\n---\n");
            assert_eq!(one_line(&parse_front_matter(&text).1.unwrap()), read, "{written:?}");
        }
        assert_eq!(one_line("\u{200b} \u{200b}"), "");
        assert_eq!(one_line("bad\nx\u{202e}"), "bad x");
    }

    #[test]
    fn a_fifo_named_like_a_skill_or_agent_is_skipped_without_blocking() {
        let dir = std::env::temp_dir().join(format!("capy-agent-files-fifo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("root");
        let home = dir.join("home");
        let skill_pipe = root.join(".agents/skills/pipe/SKILL.md");
        let agent_pipe = root.join(".agents/agents/pipe.md");
        std::fs::create_dir_all(skill_pipe.parent().unwrap()).unwrap();
        std::fs::create_dir_all(agent_pipe.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(&skill_pipe).status().unwrap().success());
        assert!(std::process::Command::new("mkfifo").arg(&agent_pipe).status().unwrap().success());
        assert!(list(&root, &home).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fifo_as_settings_json_is_ignored_without_blocking() {
        let dir = std::env::temp_dir().join(format!("capy-agent-files-settings-fifo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("root");
        let home = dir.join("home");
        let install = home.join(".claude/plugins/cache/shop/tool/1.0");
        put_file(&install.join("skills/s/SKILL.md"), "---\nname: s\ndescription: plugin\n---\n");
        put_file(
            &home.join(".claude/plugins/installed_plugins.json"),
            &format!(
                "{{\"version\":2,\"plugins\":{{\"tool@shop\":[{{\"scope\":\"user\",\"installPath\":\"{}\"}}]}}}}",
                install.to_string_lossy()
            ),
        );
        let settings = home.join(".claude/settings.json");
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(&settings).status().unwrap().success());
        let files = list(&root, &home);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "s");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_link_to_a_folder_inside_agents_is_not_followed() {
        let dir = std::env::temp_dir().join(format!("capy-agent-files-dir-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("root");
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        put_file(&root.join(".claude/agents/ok.md"), "---\nname: ok\n---\n");
        put_file(&root.join("outside/hidden.md"), "---\nname: hidden\n---\n");
        std::fs::create_dir_all(root.join(".claude/agents")).unwrap();
        std::os::unix::fs::symlink("../../outside", root.join(".claude/agents/linked")).unwrap();
        let files = list(&root, &home);
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, vec!["ok"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn put_file(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}
