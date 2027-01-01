//! Skills and subagents found in the folders agents read (`.agents`, `.claude`, `.codex`),
//! both in a Space and in the home of the machine.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FOLDERS: [&str; 3] = [".agents", ".claude", ".codex"];
const MAX_READ_BYTES: u64 = 16 * 1024;
const MAX_FILES_PER_FOLDER: usize = 500;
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
    let mut entries: Vec<_> = entries.flatten().collect();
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
        return (fallback.to_owned(), String::new());
    };
    let (meta_name, meta_description) = parse_front_matter(&text);
    let name = meta_name.map(|name| one_line(&name)).filter(|name| !name.is_empty()).unwrap_or_else(|| fallback.to_owned());
    let description = one_line(meta_description.as_deref().unwrap_or_default());
    (name, description)
}

/// Reads at most `MAX_READ_BYTES` bytes, refusing anything that is not a regular file and
/// returning `None` when the bytes are not UTF-8.
fn read_head(path: &Path) -> Option<String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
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
    let Some(end) = lines.iter().skip(1).position(|line| line.trim_end() == "---").map(|i| i + 1) else {
        return (None, None);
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
        let key = line[..colon].trim();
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
    let rest = rest.trim();
    if rest.is_empty() || is_block_indicator(rest) {
        let (parts, after) = collect_indented(body, next);
        return (parts.join(" "), after);
    }
    let (parts, after) = collect_indented(body, next);
    let value = [&[rest.to_owned()], parts.as_slice()].concat().join(" ");
    (unquote_double(&value).or_else(|| unquote_single(&value)).unwrap_or(value), after)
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
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(MAX_TEXT_CHARS).collect()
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
