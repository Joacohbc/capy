//! Skills and subagents found in the folders agents read (`.agents`, `.claude`, `.codex`),
//! both in a Space and in the home of the machine.

use crate::control::{is_hidden, is_unsafe};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FOLDERS: [&str; 3] = [".agents", ".claude", ".codex"];
const MAX_READ_BYTES: u64 = 16 * 1024;
const MAX_FILES_PER_FOLDER: usize = 500;
/// Looked at in one folder, whatever they are.
const MAX_ENTRIES_PER_FOLDER: usize = 5000;
const MAX_TEXT_CHARS: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Skill,
    Agent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Space,
    User,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentFile {
    pub kind: Kind,
    pub scope: Scope,
    pub name: String,
    pub description: String,
    pub path: String,
}

pub fn list(root: &Path, home: &Path) -> Vec<AgentFile> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    collect_scope(root, Scope::Space, &mut seen, &mut out);
    // Without a known home, its folders would be looked for in the current one.
    if home.is_absolute() && !same_dir(root, home) {
        collect_scope(home, Scope::User, &mut seen, &mut out);
    }
    out.sort_by(|a, b| {
        rank_scope(a.scope)
            .cmp(&rank_scope(b.scope))
            .then_with(|| rank_kind(a.kind).cmp(&rank_kind(b.kind)))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}

fn rank_scope(scope: Scope) -> u8 {
    match scope {
        Scope::Space => 0,
        Scope::User => 1,
    }
}

fn rank_kind(kind: Kind) -> u8 {
    match kind {
        Kind::Skill => 0,
        Kind::Agent => 1,
    }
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

fn collect_scope(base: &Path, scope: Scope, seen: &mut HashSet<PathBuf>, out: &mut Vec<AgentFile>) {
    for folder in FOLDERS {
        collect_kind(&base.join(folder).join("skills"), Kind::Skill, scope, seen, out);
        collect_kind(&base.join(folder).join("agents"), Kind::Agent, scope, seen, out);
    }
}

fn collect_kind(dir: &Path, kind: Kind, scope: Scope, seen: &mut HashSet<PathBuf>, out: &mut Vec<AgentFile>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().take(MAX_ENTRIES_PER_FOLDER).collect();
    entries.sort_by_key(|entry| entry.file_name());
    let mut read = 0;
    for entry in entries {
        if read >= MAX_FILES_PER_FOLDER {
            break;
        }
        let Some(entry_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if entry_name.starts_with('.') {
            continue;
        }
        let entry_path = entry.path();
        let (candidate, fallback) = match kind {
            Kind::Skill => (entry_path.join("SKILL.md"), entry_name),
            Kind::Agent => {
                let Some(stem) = entry_name.strip_suffix(".md") else {
                    continue;
                };
                if stem.is_empty() {
                    continue;
                }
                (entry_path, stem.to_owned())
            }
        };
        let Ok(meta) = std::fs::metadata(&candidate) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        read += 1;
        let Ok(real) = std::fs::canonicalize(&candidate) else {
            continue;
        };
        if !seen.insert(real) {
            continue;
        }
        let (name, description) = read_identity(&candidate, &fallback);
        out.push(AgentFile {
            kind,
            scope,
            name,
            description,
            path: candidate.to_string_lossy().into_owned(),
        });
    }
}

fn read_identity(path: &Path, fallback: &str) -> (String, String) {
    let Some(text) = read_head(path) else {
        return (one_line(fallback), String::new());
    };
    let (meta_name, meta_description) = parse_front_matter(&text);
    let name = meta_name.map(|name| one_line(&name)).filter(|name| !name.is_empty()).unwrap_or_else(|| one_line(fallback));
    let description = one_line(meta_description.as_deref().unwrap_or_default());
    (name, description)
}

/// Reads at most `MAX_READ_BYTES` bytes, refusing anything that is not a regular file and
/// returning `None` when the bytes are not UTF-8.
fn read_head(path: &Path) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    // Without waiting: it can become a pipe after it was looked at.
    let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_READ_BYTES).read_to_end(&mut bytes).ok()?;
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
}
