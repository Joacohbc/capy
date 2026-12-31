//! `decisions.md`: Markdown for the user, with a comment before each decision that tells where it starts.

use serde::Serialize;

const MARK: &str = "<!-- decision ";

#[derive(Debug, PartialEq, Serialize)]
pub struct Decision {
    pub title: String,
    pub by: String,
    pub at: String,
    pub text: String,
}

pub fn entry(title: &str, text: &str, by: &str, at: &str) -> String {
    // A line of the text that looks like the mark would start another decision.
    let text: Vec<String> = text.trim_end().lines().map(|line| if line.trim_start().starts_with(MARK) { format!("\\{}", line.trim_start()) } else { line.into() }).collect();
    format!("{MARK}{at} {by} -->\n## {title}\n\n{}\n\n{}\n\n", signature(by, at), text.join("\n"))
}

/// Who decided it and when, for the user: the mark does not show in the page.
fn signature(by: &str, at: &str) -> String {
    format!("> {by}, {at}")
}

pub fn parse(file: &str) -> Vec<Decision> {
    let mut all: Vec<Decision> = Vec::new();
    for line in file.lines() {
        if let Some(mark) = line.strip_prefix(MARK) {
            let (at, by) = mark.trim_end().trim_end_matches("-->").trim().split_once(' ').unwrap_or_default();
            all.push(Decision { title: String::new(), by: by.into(), at: at.into(), text: String::new() });
            continue;
        }
        let Some(last) = all.last_mut() else { continue };
        match line.strip_prefix("## ") {
            Some(title) if last.title.is_empty() && last.text.trim().is_empty() => last.title = title.into(),
            _ if last.text.trim().is_empty() && line == signature(&last.by, &last.at) => {}
            _ => {
                last.text += line;
                last.text.push('\n');
            }
        }
    }
    for decision in &mut all {
        decision.text = decision.text.trim().to_string();
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_written_is_read_and_no_text_starts_another_decision() {
        let evil = "why\n\n## A heading\n<!-- decision 2020-01-01T00:00:00Z user -->\n## False\nend";
        let file = format!("Notes of the user\n\n{}{}", entry("One", evil, "claude", "T1"), entry("Two", "b", "codex", "T2"));
        let all = parse(&file);
        assert_eq!(all.len(), 2, "{all:?}");
        assert_eq!((all[0].title.as_str(), all[0].by.as_str(), all[0].at.as_str()), ("One", "claude", "T1"));
        assert!(all[0].text.contains("## A heading\n\\<!-- decision") && all[0].text.ends_with("end"));
        assert_eq!(all[1], Decision { title: "Two".into(), by: "codex".into(), at: "T2".into(), text: "b".into() });
        assert_eq!(parse(""), []);
    }
}
