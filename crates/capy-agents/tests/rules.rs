//! The rules of each agent against screens captured from the real programs
//! (`tests/screens/<agent>-<state>[-detail].txt`: first line is the title, the rest the screen).

use capy_agents::{catalog, find, Condition, Region, Rule, RuleSet, RuleState, MAX_CONDITION_DEPTH, MAX_PATTERN_LEN, MAX_RULES};

fn rules_of(agent: &str) -> RuleSet {
    RuleSet::new(&find(agent).unwrap().rules)
}

fn capture(name: &str) -> (String, String) {
    let path = format!("{}/tests/screens/{name}.txt", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let (title, screen) = text.split_once('\n').unwrap();
    (title.to_string(), screen.to_string())
}

fn state(agent: &str, title: &str, screen: &str) -> Option<RuleState> {
    rules_of(agent).evaluate(title, screen).map(|(_, state)| state)
}

fn rule(id: &str, state: RuleState, priority: u16, region: Region, when: Condition) -> Rule {
    Rule { id: id.into(), state, priority, region, when }
}

fn text(value: &str) -> Condition {
    Condition::Text(value.into())
}

#[test]
fn every_capture_gives_the_state_in_its_name() {
    let dir = format!("{}/tests/screens", env!("CARGO_MANIFEST_DIR"));
    let mut wrong = Vec::new();
    let mut seen = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let name = entry.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned();
        let mut parts = name.split('-');
        let agent = parts.next().unwrap();
        let expected = match parts.next().unwrap() {
            "working" => RuleState::Working,
            "waiting" => RuleState::Waiting,
            "idle" => RuleState::Idle,
            "keep" => RuleState::Keep,
            other => panic!("unknown state {other} in {name}"),
        };
        let (title, screen) = capture(&name);
        let rules = rules_of(agent);
        let got = rules.evaluate(&title, &screen);
        if got.map(|(_, state)| state) != Some(expected) {
            wrong.push(format!("{name}: {got:?}"));
        }
        seen += 1;
    }
    assert_eq!(seen, 29);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_dialog_quoted_in_the_conversation_is_not_a_dialog() {
    let quoted = "● The old screen said:\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n tab to amend · esc to cancel\n  ↑/↓ to navigate · enter to select · esc to cancel\n  Would you like to run the following command?\n  Press enter to confirm or esc to cancel\n  Action Required · 1 needs you\n  △ Permission required\n  ↑↓ select  enter submit  esc dismiss\n  ↑/↓ Navigate · enter Select · esc Skip\n  Do you trust the contents of this project?\n";
    for name in ["claude-idle", "codex-idle", "agy-idle", "opencode-idle"] {
        let agent = name.split('-').next().unwrap();
        let (title, screen) = capture(name);
        assert_eq!(state(agent, &title, &format!("{quoted}{screen}")), Some(RuleState::Idle), "{name}");
    }
}

#[test]
fn a_spinner_quoted_in_the_conversation_is_not_work() {
    let quoted = "● It printed:\n✢ Cogitating… (1s · ↓ 90 tokens)\n• Working (10s • esc to interrupt)\n⣽ Generating...\n   ⬝⬝⬝⬝⬝⬝⬝⬝ esc interrupt\n\n";
    for name in ["claude-idle", "codex-idle", "agy-idle", "opencode-idle"] {
        let agent = name.split('-').next().unwrap();
        let (title, screen) = capture(name);
        let far = "  a line of the answer\n".repeat(14);
        assert_eq!(state(agent, &title, &format!("{quoted}{far}{screen}")), Some(RuleState::Idle), "{name}");
    }
}

#[test]
fn an_answer_that_mentions_times_or_ends_in_an_ellipsis_is_not_work() {
    for (name, answer) in [("codex-idle", "• Took a while (3s)\n• Wait (2m 10s) more"), ("claude-idle", "* and so on…\n· more items…")] {
        let agent = name.split('-').next().unwrap();
        let (_, screen) = capture(name);
        let lines: Vec<&str> = screen.lines().filter(|line| !line.trim().is_empty()).collect();
        let at = lines.iter().rposition(|line| line.starts_with(['›', '❯'])).unwrap() - usize::from(agent == "claude");
        let with_answer = format!("{}\n{answer}\n{}", lines[..at].join("\n"), lines[at..].join("\n"));
        assert_eq!(state(agent, "", &with_answer), Some(RuleState::Idle), "{name}");
    }
}

/// An unknown menu must reach the fallback, where the bell still counts.
#[test]
fn a_numbered_menu_is_not_a_free_prompt() {
    assert_eq!(state("claude", "", "Something new\n ❯ 1. First\n   2. Second"), None);
    assert_eq!(state("codex", "", "Something new\n› 1. First\n  2. Second"), None);
    assert_eq!(state("agy", "", "Something new\n> 1. First\n  2. Second"), None);
}

#[test]
fn a_long_permission_dialog_is_still_a_dialog() {
    let (title, screen) = capture("opencode-waiting-permission");
    let row = "  ┃  $ curl -sI https://example.com -o probe.txt\n";
    let long = screen.replace(row, &format!("{row}{}", "  ┃    + a line of the change\n".repeat(20)));
    assert_ne!(long, screen);
    assert_eq!(state("opencode", &title, &long), Some(RuleState::Waiting));
}

#[test]
fn the_screen_is_enough_when_the_title_is_missing() {
    for (name, expected) in [
        ("claude-working-silent-command", RuleState::Working),
        ("claude-waiting-permission", RuleState::Waiting),
        ("claude-idle", RuleState::Idle),
        ("codex-working-silent-command", RuleState::Working),
        ("agy-waiting-question", RuleState::Waiting),
        ("agy-working-silent-command", RuleState::Working),
        ("agy-idle", RuleState::Idle),
    ] {
        let (_, screen) = capture(name);
        assert_eq!(state(name.split('-').next().unwrap(), "", &screen), Some(expected), "{name}");
    }
}

/// The last line of the agy captures is the user's own status line, not part of the program.
#[test]
fn antigravity_rules_do_not_need_a_custom_status_line() {
    for (name, expected) in [
        ("agy-working", RuleState::Working),
        ("agy-working-silent-command", RuleState::Working),
        ("agy-waiting-question", RuleState::Waiting),
        ("agy-waiting-trust", RuleState::Waiting),
        ("agy-idle", RuleState::Idle),
    ] {
        let (title, screen) = capture(name);
        let lines: Vec<&str> = screen.lines().filter(|line| !line.trim().is_empty()).collect();
        let without = lines[..lines.len() - 1].join("\n");
        assert_eq!(state("agy", &title, &without), Some(expected), "{name}");
    }
}

#[test]
fn unrelated_screens_match_no_rule() {
    for agent in catalog() {
        assert_eq!(state(&agent.id, "", ""), None, "{}", agent.id);
        assert_eq!(state(&agent.id, "zsh", "$ ls\nCargo.toml  README.md\n$ "), None, "{}", agent.id);
    }
}

#[test]
fn catalogue_rules_are_all_valid_and_have_unique_ids() {
    for agent in catalog() {
        let mut ids: Vec<&str> = agent.rules.iter().map(|rule| rule.id.as_str()).collect();
        ids.sort_unstable();
        let mut accepted = RuleSet::new(&agent.rules).ids().into_iter().map(String::from).collect::<Vec<_>>();
        accepted.sort_unstable();
        assert!(!ids.is_empty(), "{}", agent.id);
        assert_eq!(accepted, ids, "{}: a rule was rejected", agent.id);
        ids.dedup();
        assert_eq!(ids.len(), agent.rules.len(), "{}: repeated id", agent.id);
    }
}

#[test]
fn the_highest_priority_wins_and_ties_keep_the_given_order() {
    let rules = RuleSet::new(&[
        rule("low", RuleState::Idle, 1, Region::Screen, text("x")),
        rule("first", RuleState::Working, 9, Region::Screen, text("x")),
        rule("second", RuleState::Waiting, 9, Region::Screen, text("x")),
        rule("other", RuleState::Waiting, 99, Region::Screen, text("absent")),
    ]);
    assert_eq!(rules.evaluate("", "x"), Some(("first", RuleState::Working)));
    assert_eq!(rules.ids(), ["other", "first", "second", "low"]);
}

#[test]
fn regions_limit_what_a_rule_sees() {
    let screen = "alpha\n────────\nbeta\n\n   \n──────── name ──\ngamma\n\ndelta\n\n";
    let sees = |region, value: &str| RuleSet::new(&[rule("r", RuleState::Idle, 1, region, text(value))]).evaluate("the title", screen).is_some();
    assert!(sees(Region::Title, "the title") && !sees(Region::Title, "alpha"));
    assert!(sees(Region::Screen, "alpha") && !sees(Region::Screen, "the title"));
    assert!(sees(Region::Bottom(2), "gamma\ndelta") && !sees(Region::Bottom(2), "name"));
    assert!(sees(Region::Bottom(500), "alpha") && !sees(Region::Bottom(0), "delta"));
    assert!(sees(Region::AfterLastRule, "gamma") && !sees(Region::AfterLastRule, "beta"));
    let no_line = RuleSet::new(&[rule("r", RuleState::Idle, 1, Region::AfterLastRule, text("alpha"))]);
    assert_eq!(no_line.evaluate("", "alpha\nbeta"), None, "without a horizontal rule the region is empty");
}

#[test]
fn conditions_combine() {
    let when = Condition::All(vec![
        Condition::Any(vec![text("one"), Condition::Regex(r"(?m)^t[aeiou]o$".into())]),
        Condition::Not(Box::new(text("stop"))),
    ]);
    let rules = RuleSet::new(&[rule("r", RuleState::Keep, 1, Region::Screen, when)]);
    assert_eq!(rules.evaluate("", "a one"), Some(("r", RuleState::Keep)));
    assert_eq!(rules.evaluate("", "x\ntio\ny"), Some(("r", RuleState::Keep)));
    assert_eq!(rules.evaluate("", "ONE"), None, "case matters");
    assert_eq!(rules.evaluate("", "one stop"), None);
}

#[test]
fn a_bad_rule_is_left_out_and_the_others_stay() {
    let nested = |levels: usize| (0..levels).fold(text("x"), |inner, _| Condition::Not(Box::new(inner)));
    let bad = [
        rule("regex", RuleState::Idle, 5, Region::Screen, Condition::Regex("(".into())),
        rule("empty-text", RuleState::Idle, 5, Region::Screen, text("")),
        rule("empty-regex", RuleState::Idle, 5, Region::Screen, Condition::Regex(String::new())),
        rule("empty-all", RuleState::Idle, 5, Region::Screen, Condition::All(vec![])),
        rule("empty-any", RuleState::Idle, 5, Region::Screen, Condition::Any(vec![])),
        rule("inner", RuleState::Idle, 5, Region::Screen, Condition::Any(vec![text("x"), Condition::Regex("[".into())])),
        rule("long", RuleState::Idle, 5, Region::Screen, text(&"x".repeat(MAX_PATTERN_LEN + 1))),
        rule("deep", RuleState::Idle, 5, Region::Screen, nested(MAX_CONDITION_DEPTH)),
        rule("", RuleState::Idle, 5, Region::Screen, text("x")),
    ];
    let good = rule("good", RuleState::Working, 1, Region::Screen, text("x"));
    let mut all = bad.to_vec();
    all.push(good);
    assert_eq!(RuleSet::new(&all).ids(), ["good"]);
    let allowed = rule("allowed", RuleState::Idle, 5, Region::Screen, nested(MAX_CONDITION_DEPTH - 1));
    assert_eq!(RuleSet::new(&[allowed]).ids(), ["allowed"], "a leaf counts as one level");
}

#[test]
fn the_number_of_rules_is_capped() {
    let many: Vec<Rule> = (0..MAX_RULES + 10).map(|i| rule(&format!("r{i}"), RuleState::Idle, 1, Region::Screen, text("x"))).collect();
    let kept = RuleSet::new(&many);
    assert_eq!(kept.ids().len(), MAX_RULES);
    assert_eq!(kept.ids()[0], "r0");
}

#[test]
fn rules_are_written_in_json_like_this() {
    let json = r#"{ "id": "r", "state": "waiting", "priority": 7, "region": { "bottom": 3 }, "when": { "all": [{ "text": "a" }, { "not": { "regex": "b" } }] } }"#;
    let parsed: Rule = serde_json::from_str(json).unwrap();
    let when = Condition::All(vec![text("a"), Condition::Not(Box::new(Condition::Regex("b".into())))]);
    assert_eq!(parsed, rule("r", RuleState::Waiting, 7, Region::Bottom(3), when));
    assert_eq!(serde_json::from_str::<Region>("\"afterLastRule\"").unwrap(), Region::AfterLastRule);
    assert!(serde_json::from_str::<Rule>(&json.replace("\"priority\"", "\"extra\": 1, \"priority\"")).is_err());
}
