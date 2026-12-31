//! One decision in Markdown for the user, with a comment that keeps who took it and when.

use serde::Serialize;

const MARK: &str = "<!-- decision ";

#[derive(Debug, PartialEq, Serialize)]
pub struct Decision {
    pub title: String,
    pub by: String,
    pub at: String,
    pub text: String,
}

/// `title`: already escaped. `shown`: the same moment as `at`, for the user. The comment does not show in the page.
pub fn page(title: &str, text: &str, by: &str, at: &str, shown: &str) -> String {
    format!("{MARK}{at} {by} -->\n# {title}\n\n> {by}, {shown}\n\n{}\n", text.trim_end())
}

/// The user may have changed it, or written it.
pub fn parse(page: &str) -> Decision {
    let (first, rest) = page.split_once('\n').unwrap_or((page, ""));
    let mark = first.strip_prefix(MARK).and_then(|mark| mark.trim_end().strip_suffix("-->")?.trim().split_once(' '));
    let (at, by) = mark.unwrap_or_default();
    let body = if mark.is_some() { rest } else { page }.trim();
    let (title, text) = match body.strip_prefix("# ") {
        Some(body) => body.split_once('\n').unwrap_or((body, "")),
        None => ("", body),
    };
    let text = text.trim_start();
    let signature = mark.and_then(|_| text.strip_prefix(&format!("> {by}, "))).map(|rest| rest.split_once('\n').map_or("", |(_, text)| text));
    Decision { title: super::unescaped(title.trim()), by: by.into(), at: at.into(), text: signature.unwrap_or(text).trim().into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_written_is_read_and_also_what_the_user_writes() {
        let text = "> claude, quoted\n\n# A heading\n<!-- decision 2020-01-01T00:00:00Z user -->\nend";
        let written = parse(&page("One", text, "claude", "T1", "today"));
        assert_eq!(written, Decision { title: "One".into(), by: "claude".into(), at: "T1".into(), text: text.into() });
        assert_eq!(parse("# Mine\n\nwhy\n"), Decision { title: "Mine".into(), by: "".into(), at: "".into(), text: "why".into() });
        assert_eq!(parse("only text").text, "only text");
        assert_eq!(parse(""), Decision { title: "".into(), by: "".into(), at: "".into(), text: "".into() });
    }
}
