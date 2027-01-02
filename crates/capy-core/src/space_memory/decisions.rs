//! One decision in Markdown for the user, with a comment that keeps who took it and when.

use serde::Serialize;

const MARK: &str = "<!-- decision ";
/// At the end of one that is not valid any more.
const REPLACED: &str = "\n\n<!-- replaced by ";

#[derive(Debug, PartialEq, Serialize)]
pub struct Decision {
    pub title: String,
    pub by: String,
    pub at: String,
    pub text: String,
    /// The id of the one that replaced it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced: Option<String>,
}

/// `title`: already escaped. `shown`: the same moment as `at`, for the user. The comment does not show in the page.
pub fn page(title: &str, text: &str, by: &str, at: &str, shown: &str) -> String {
    format!("{MARK}{at} {by} -->\n# {title}\n\n> {by}, {shown}\n\n{}\n", text.trim_end())
}

/// Without the mark of [`replaced_by`], and the id that it had.
fn successor(page: &str) -> (&str, Option<&str>) {
    let found = page.trim_end().strip_suffix(" -->").and_then(|page| page.rsplit_once(REPLACED));
    match found.filter(|(_, id)| id.strip_prefix('D').is_some_and(|number| number.bytes().all(|b| b.is_ascii_digit()))) {
        Some((page, id)) => (page, Some(id)),
        None => (page, None),
    }
}

pub fn replaced_by(page: &str, id: &str) -> String {
    format!("{}{REPLACED}{id} -->\n", without_successor(page).trim_end())
}

pub fn without_successor(page: &str) -> String {
    match successor(page) {
        (page, Some(_)) => format!("{page}\n"),
        (page, None) => page.into(),
    }
}

/// The same page with another text, which `change` makes from the one that it has.
pub fn with_text(page: &str, change: impl FnOnce(&str) -> Result<String, String>) -> Result<String, String> {
    let text = parse(page).text;
    let at = page.rfind(&text).unwrap_or(page.len());
    Ok(format!("{}{}{}", &page[..at], change(&text)?, &page[at + text.len()..]))
}

/// The user may have changed it, or written it.
pub fn parse(page: &str) -> Decision {
    let (page, replaced) = successor(page);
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
    Decision { title: super::unescaped(title.trim()), by: by.into(), at: at.into(), text: signature.unwrap_or(text).trim().into(), replaced: replaced.map(String::from) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_written_is_read_and_also_what_the_user_writes() {
        let text = "> claude, quoted\n\n# A heading\n<!-- decision 2020-01-01T00:00:00Z user -->\nend";
        let written = parse(&page("One", text, "claude", "T1", "today"));
        assert_eq!(written, Decision { title: "One".into(), by: "claude".into(), at: "T1".into(), text: text.into(), replaced: None });
        assert_eq!(parse("# Mine\n\nwhy\n"), Decision { title: "Mine".into(), by: "".into(), at: "".into(), text: "why".into(), replaced: None });
        assert_eq!(parse("only text").text, "only text");
        assert_eq!(parse(""), Decision { title: "".into(), by: "".into(), at: "".into(), text: "".into(), replaced: None });
    }

    #[test]
    fn another_text_or_a_successor_leave_the_rest_as_it_is() {
        let first = page("One", "why\n\nwhy not", "claude", "T1", "today");
        let edited = with_text(&first, |text| Ok(text.replace("not", "yes"))).unwrap();
        assert_eq!(edited, page("One", "why\n\nwhy yes", "claude", "T1", "today"));
        assert!(with_text(&first, |_| Err("no".into())).is_err());
        let old = replaced_by(&first, "D12");
        assert_eq!((parse(&old).replaced.as_deref(), parse(&old).text), (Some("D12"), parse(&first).text));
        assert_eq!(parse(&replaced_by(&old, "D13")).replaced.as_deref(), Some("D13"));
        assert_eq!(without_successor(&old), first);
        assert_eq!(parse("text\n\n<!-- replaced by me -->").replaced, None);
    }
}
