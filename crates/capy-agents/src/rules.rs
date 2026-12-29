//! State rules: data that says how an agent's screen looks while it works, waits or rests.

use std::cmp::Reverse;

use regex_lite::Regex;
use serde::{Deserialize, Serialize};

pub const MAX_RULES: usize = 64;
pub const MAX_PATTERN_LEN: usize = 1024;
pub const MAX_CONDITION_DEPTH: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuleState {
    Working,
    Waiting,
    Idle,
    /// The screen says nothing about the turn (a viewer or menu is open): keep the previous state.
    Keep,
}

/// Part of the terminal a rule looks at. Blank lines never count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Region {
    Title,
    Screen,
    /// The last n lines.
    Bottom(u16),
    /// The lines below the last horizontal rule (a line that starts with at least three `─`).
    AfterLastRule,
}

// Externally tagged on purpose: `postcard` cannot decode untagged enums.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Condition {
    /// Case-sensitive substring.
    Text(String),
    /// Regular expression over the whole region (`(?m)` for line anchors).
    Regex(String),
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub state: RuleState,
    pub priority: u16,
    pub region: Region,
    pub when: Condition,
}

#[derive(Debug)]
struct CompiledRule {
    id: String,
    state: RuleState,
    priority: u16,
    region: Region,
    when: CompiledCondition,
}

#[derive(Debug)]
enum CompiledCondition {
    Text(String),
    Regex(Regex),
    All(Vec<CompiledCondition>),
    Any(Vec<CompiledCondition>),
    Not(Box<CompiledCondition>),
}

impl CompiledCondition {
    fn matches(&self, text: &str) -> bool {
        match self {
            Self::Text(needle) => text.contains(needle.as_str()),
            Self::Regex(regex) => regex.is_match(text),
            Self::All(items) => items.iter().all(|item| item.matches(text)),
            Self::Any(items) => items.iter().any(|item| item.matches(text)),
            Self::Not(inner) => !inner.matches(text),
        }
    }
}

/// Rules ready to evaluate, highest priority first. Rules that are invalid or over the limits are
/// left out one by one, so a bad rule never disables the others.
#[derive(Debug, Default)]
pub struct RuleSet {
    rules: Vec<CompiledRule>,
}

impl RuleSet {
    pub fn new(rules: &[Rule]) -> Self {
        let mut compiled = Vec::new();
        for rule in rules {
            if compiled.len() == MAX_RULES {
                break;
            }
            if rule.id.is_empty() {
                continue;
            }
            let Some(when) = compile_condition(&rule.when, 1) else {
                continue;
            };
            compiled.push(CompiledRule {
                id: rule.id.clone(),
                state: rule.state,
                priority: rule.priority,
                region: rule.region,
                when,
            });
        }
        compiled.sort_by_key(|rule| Reverse(rule.priority));
        Self { rules: compiled }
    }

    /// Ids of the rules in evaluation order.
    pub fn ids(&self) -> Vec<&str> {
        self.rules.iter().map(|rule| rule.id.as_str()).collect()
    }

    /// The first rule that matches, as (id, state).
    pub fn evaluate(&self, title: &str, screen: &str) -> Option<(&str, RuleState)> {
        if self.rules.is_empty() {
            return None;
        }
        let title = title.trim_end();
        let normalized_title;
        let title = if title.contains('\n') {
            normalized_title = NormalizedText::new(title);
            normalized_title.all()
        } else {
            title
        };
        let screen = NormalizedText::new(screen);
        for rule in &self.rules {
            let region = match rule.region {
                Region::Title => title,
                Region::Screen => screen.all(),
                Region::Bottom(lines) => screen.bottom(lines),
                Region::AfterLastRule => screen.after_last_rule(),
            };
            if rule.when.matches(region) {
                return Some((rule.id.as_str(), rule.state));
            }
        }
        None
    }
}

fn valid_pattern(pattern: &str) -> bool {
    !pattern.is_empty() && pattern.len() <= MAX_PATTERN_LEN
}

fn compile_condition(condition: &Condition, depth: usize) -> Option<CompiledCondition> {
    if depth > MAX_CONDITION_DEPTH {
        return None;
    }
    match condition {
        Condition::Text(text) => {
            if !valid_pattern(text) {
                return None;
            }
            Some(CompiledCondition::Text(text.clone()))
        }
        Condition::Regex(pattern) => {
            if !valid_pattern(pattern) {
                return None;
            }
            Regex::new(pattern).ok().map(CompiledCondition::Regex)
        }
        Condition::All(items) => compile_all(items, depth).map(CompiledCondition::All),
        Condition::Any(items) => compile_all(items, depth).map(CompiledCondition::Any),
        Condition::Not(inner) => compile_condition(inner, depth + 1).map(|inner| CompiledCondition::Not(Box::new(inner))),
    }
}

fn compile_all(items: &[Condition], depth: usize) -> Option<Vec<CompiledCondition>> {
    if items.is_empty() {
        return None;
    }
    let mut compiled = Vec::with_capacity(items.len());
    for item in items {
        compiled.push(compile_condition(item, depth + 1)?);
    }
    Some(compiled)
}

struct NormalizedText {
    text: String,
    lines: Vec<(usize, usize)>,
    last_rule: Option<usize>,
}

impl NormalizedText {
    fn new(raw: &str) -> Self {
        let mut text = String::with_capacity(raw.len());
        let mut lines = Vec::new();
        for line in raw.lines() {
            let line = line.trim_end();
            if line.is_empty() {
                continue;
            }
            if !lines.is_empty() {
                text.push('\n');
            }
            let start = text.len();
            text.push_str(line);
            lines.push((start, text.len()));
        }
        let last_rule = lines.iter().rposition(|&(start, end)| text[start..end].starts_with("───"));
        Self { text, lines, last_rule }
    }

    fn all(&self) -> &str {
        &self.text
    }

    fn bottom(&self, count: u16) -> &str {
        let count = count as usize;
        if count == 0 || self.lines.is_empty() {
            return "";
        }
        let first = self.lines.len().saturating_sub(count);
        &self.text[self.lines[first].0..]
    }

    fn after_last_rule(&self) -> &str {
        let Some(rule) = self.last_rule else {
            return "";
        };
        let Some(next) = self.lines.get(rule + 1) else {
            return "";
        };
        &self.text[next.0..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(region: Region, when: Condition) -> Rule {
        Rule { id: "r".into(), state: RuleState::Working, priority: 1, region, when }
    }

    #[test]
    fn trailing_spaces_and_blank_lines_do_not_change_a_match() {
        let rules = RuleSet::new(&[rule(Region::Bottom(1), Condition::Text("done".into()))]);
        assert!(rules.evaluate("title  ", "first   \n\n   \ndone   \n\n").is_some());
        assert!(rules.evaluate("title  ", "first\n\n\n   \n").is_none());
    }

    #[test]
    fn a_horizontal_rule_is_a_line_of_three_dashes() {
        let rules = RuleSet::new(&[rule(Region::AfterLastRule, Condition::Text("after".into()))]);
        assert!(rules.evaluate("", "before\n───\nafter").is_some());
        assert!(rules.evaluate("", "before\n──\nafter").is_none());
    }
}
