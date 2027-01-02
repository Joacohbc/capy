//! The plans of a Space (D88): free text, what comes next and a state. One is Markdown with a comment
//! in its first line, so that the user reads and edits it like any other file.

use super::*;

pub(super) const FOLDER: &str = "plans";
const MARK: &str = "<!-- plan ";
pub const MAX_PLANS: usize = 100;
const MAX_NEXT: usize = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Progress {
    #[default]
    Active,
    Paused,
    Done,
}

impl Progress {
    pub fn name(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Done => "done",
        }
    }

    fn named(name: &str) -> Option<Self> {
        [Self::Active, Self::Paused, Self::Done].into_iter().find(|state| state.name() == name)
    }
}

/// What the comment of its first line says.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Head {
    #[serde(default)]
    pub state: Progress,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub next: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(flatten)]
    other: Map<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub(super) struct Plan {
    #[serde(flatten)]
    pub head: Head,
    pub text: String,
}

/// The user may have written it without the comment, or broken it: then all is text.
pub(super) fn parse(page: &str) -> Plan {
    let (first, rest) = page.split_once('\n').unwrap_or((page, ""));
    let head = first.strip_prefix(MARK).and_then(|mark| serde_json::from_str(mark.trim_end().strip_suffix("-->")?).ok());
    match head {
        Some(head) => Plan { head, text: rest.trim_start_matches('\n').into() },
        None => Plan { text: page.into(), ..Plan::default() },
    }
}

fn page(plan: &Plan) -> String {
    // Nothing in it may end the comment.
    let head = serde_json::to_string(&plan.head).unwrap_or_default().replace('>', "\\u003e");
    format!("{MARK}{head} -->\n\n{}\n", plan.text.trim_end())
}

/// The same page with another text, which `change` makes from the one that it has.
pub(super) fn with_text(page_now: &str, change: impl FnOnce(&str) -> Result<String, String>) -> Result<String, String> {
    let plan = parse(page_now);
    let text = change(&plan.text)?;
    Ok(page(&Plan { text, ..plan }))
}

pub(super) fn file_of(name: &str) -> String {
    format!("{FOLDER}/{name}.md")
}

/// Like a topic, but not a number: in the archive that is a decision.
pub(super) fn check_name(name: &str) -> Result<(), String> {
    check_topic(name).map_err(|e| e.replace("a topic", "a plan"))?;
    if name.bytes().all(|b| b.is_ascii_digit()) || matches!(name, NONE | DECISIONS | keep::ARCHIVED) {
        return Err(format!("{name} cannot be the name of a plan: choose one that says what it is about"));
    }
    Ok(())
}

/// What an agent asks to change.
pub(super) struct Asked<'a> {
    pub text: Option<&'a str>,
    pub next: Option<&'a str>,
    pub state: Option<&'a str>,
    pub version: Option<&'a str>,
}

impl Memory {
    pub(super) fn plan_in(&self, file: &str) -> Result<Option<Plan>, String> {
        Ok(self.text(file, MAX_TOPIC_BYTES)?.map(|(page, _)| parse(&page)))
    }

    pub(super) fn plan_names(&self) -> Result<Vec<String>, String> {
        let mut names: Vec<String> = self.repo.list(FOLDER, ".md")?.into_iter().map(|entry| entry.name).filter(|name| check_name(name).is_ok()).collect();
        names.sort_unstable();
        Ok(names)
    }

    /// For the start of `memory`: nothing when there is none.
    pub(super) fn plan_lines(&self) -> Result<(Vec<String>, Vec<Value>), String> {
        let (mut lines, mut data, mut others) = (vec![], vec![], 0);
        for name in self.plan_names()? {
            let plan = match self.plan_in(&file_of(&name)) {
                Ok(Some(plan)) => plan,
                Ok(None) => continue,
                // One that cannot be read does not hide the rest.
                Err(why) => {
                    lines.push(format!("| {name}: ({})", one_line(&why)));
                    continue;
                }
            };
            if plan.head.state != Progress::Active {
                others += 1;
                continue;
            }
            let next = one_line(&plan.head.next);
            lines.push(format!("| {name}{}{next}", if next.is_empty() { "" } else { ", next: " }));
            data.push(json!({ "plan": name, "next": next }));
        }
        if !lines.is_empty() || others > 0 {
            let rest = if others > 0 { format!("; {others} paused or done: plan lists them") } else { String::new() };
            lines.insert(0, format!("Plans in progress ({}); read one with plan <name>{rest}:", data.len()));
        }
        Ok((lines, data))
    }

    fn plans(&self) -> Result<Reply, String> {
        let names = self.plan_names()?;
        let mut lines = vec![if names.is_empty() { "No plans yet: add one with plan <name> --text <text>.".to_string() } else { format!("Plans ({}). {NOTICE}", names.len()) }];
        let mut data = vec![];
        for name in &names {
            let plan = match self.plan_in(&file_of(name)) {
                Ok(Some(plan)) => plan,
                Ok(None) => continue,
                Err(why) => {
                    lines.push(format!("| {name}: ({})", one_line(&why)));
                    continue;
                }
            };
            let next = one_line(&plan.head.next);
            lines.push(format!("| {name} [{}]{}{next}", plan.head.state.name(), if next.is_empty() { "" } else { " next: " }));
            data.push(json!({ "plan": name, "state": plan.head.state, "next": next }));
        }
        Ok(reply(lines.join("\n"), json!({ "notice": NOTICE_DATA, "writtenByAgents": data })))
    }

    pub(super) fn one_plan(&self, name: &str) -> Result<Reply, String> {
        let thing = keep::Thing { kind: keep::Kind::Plan, name: name.into() };
        let is_archived = self.is_archived(&thing)?;
        let file = self.place_of_thing(&thing, is_archived);
        let (bytes, is_cut) = self.repo.read(&file, MAX_TOPIC_BYTES)?.ok_or_else(|| format!("there is no plan {name}: plan lists them, and plan {name} --text <text> writes it"))?;
        let version = version_of(&bytes);
        let plan = parse(&shown_text(bytes, is_cut));
        let (mut all, _) = self.task_list()?;
        all.retain(|task| task.plan.as_deref() == Some(name));
        let (tasks, omitted) = tasks::listed(&all);
        let next = one_line(&plan.head.next);
        let mut lines = vec![format!("{name} [{}{}], version {version}. {NOTICE}", plan.head.state.name(), if is_archived { ", archived" } else { "" }), String::new()];
        lines.extend((!next.is_empty()).then(|| format!("| Next: {next}\n|")));
        lines.push(marked(&plan.text));
        lines.extend(is_cut.then(|| format!("(cut: only the first {MAX_TOPIC_BYTES} bytes are shown)")));
        if !tasks.is_empty() {
            lines.extend([String::new(), format!("Its tasks ({}{}):", all.len(), if omitted > 0 { format!(", without {omitted} older done ones") } else { String::new() })]);
            lines.extend(tasks.iter().map(|task| tasks::shown(task)));
        }
        let data = json!({ "notice": NOTICE_DATA, "version": version, "archived": is_archived, "cut": is_cut, "writtenByAgents": { "plan": name, "state": plan.head.state, "next": next, "text": plan.text, "tasks": tasks.iter().map(|task| tasks::data(task, false)).collect::<Vec<_>>() } });
        Ok(reply(lines.join("\n"), data))
    }

    /// `plan`: lists them, reads one, or writes what is given of it and leaves the rest.
    pub(super) fn plan(&self, name: Option<&str>, asked: Asked, author: &Author) -> Result<Reply, String> {
        let Some(name) = name else { return self.plans() };
        check_name(name)?;
        if asked.text.is_none() && asked.next.is_none() && asked.state.is_none() {
            return self.one_plan(name);
        }
        let next = asked.next.map(|next| if next == NONE { String::new() } else { one_line(next) });
        if next.as_ref().is_some_and(|next| next.chars().count() > MAX_NEXT) {
            return Err(format!("next takes up to {MAX_NEXT} characters: what comes next, in a sentence"));
        }
        let (is_new, state, version) = self.write(|| {
            let file = file_of(name);
            let known = self.repo.read(&file, MAX_TOPIC_BYTES)?;
            if known.is_none() {
                self.check_free(name)?;
                if self.plan_names()?.len() >= MAX_PLANS {
                    return Err(format!("the memory already has {MAX_PLANS} plans: archive some"));
                }
            }
            let mut plan = match (&known, asked.text) {
                (None, None) => return Err(format!("there is no plan {name}: write it with --text")),
                (None, _) => Plan::default(),
                (Some((bytes, is_cut)), text) => {
                    if text.is_some() && asked.version != Some(version_of(bytes).as_str()) {
                        let why = if asked.version.is_some() { "changed after you read it" } else { "already has a text" };
                        return Err(format!("{name} {why}, so nothing was saved: read it with plan {name}, and save yours with the version it tells. To change only a part, use edit"));
                    }
                    if *is_cut {
                        return Err(format!("{name} has more than {MAX_TOPIC_BYTES} bytes, and only the user can change it"));
                    }
                    parse(&String::from_utf8(bytes.clone()).map_err(|_| "its text is not valid: the user has to correct it")?)
                }
            };
            if let Some(text) = asked.text {
                plan.text = text.into();
            }
            if let Some(next) = &next {
                plan.head.next = next.clone();
            }
            if let Some(state) = asked.state.and_then(Progress::named) {
                plan.head.state = state;
            }
            plan.head.by = author.name().into();
            let page = page(&plan);
            if page.len() > MAX_TOPIC_BYTES {
                return Err(format!("a plan takes up to {MAX_TOPIC_BYTES} bytes"));
            }
            let result = (known.is_none(), plan.head.state, version_of(page.as_bytes()));
            Ok(Change { files: vec![(file, Some(page.into_bytes()))], message: signed(&format!("Plan {name}, {}", plan.head.state.name()), author), result })
        })?;
        let what = if is_new { "was saved" } else { "was changed" };
        let hint = if state == Progress::Done { format!(". When nobody needs it, archive {name}") } else { String::new() };
        Ok(reply(format!("the plan {name} {what}; it is {}, version {version}{hint}", state.name()), json!({ "plan": name, "state": state, "version": version })))
    }

    /// A topic and a plan with one name would not be told apart.
    pub(super) fn check_free(&self, name: &str) -> Result<(), String> {
        for kind in [keep::Kind::Topic, keep::Kind::Plan] {
            // The archive has the decisions with their number, which no plan can be called.
            if kind == keep::Kind::Plan && check_name(name).is_err() {
                continue;
            }
            let thing = keep::Thing { kind, name: name.into() };
            if self.is_archived(&thing)? {
                return Err(format!("{name} is archived, so nothing was saved: to write in it, bring it back with archive {name} --restore"));
            }
            if self.repo.read(&self.place_of_thing(&thing, false), 0)?.is_some() {
                return Err(format!("there is already a {} named {name}, so nothing was saved: choose another name", thing.kind()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_also_with_what_the_user_adds() {
        let plan = Plan { head: Head { state: Progress::Paused, next: "a --> b".into(), by: "claude".into(), other: Map::new() }, text: "# Plan\n\n<!-- mine -->".into() };
        let written = page(&plan);
        assert_eq!(written.matches("-->").count(), 2, "{written}");
        let read = parse(&written);
        assert_eq!((read.head.state, read.head.next.as_str(), read.text.trim_end()), (Progress::Paused, "a --> b", "# Plan\n\n<!-- mine -->"));
        let more = parse(&written.replacen("{", "{\"mine\":1,", 1));
        assert!(page(&more).contains("\"mine\":1"));
        for text in ["only text", "<!-- plan {broken -->\ntext", ""] {
            assert_eq!((parse(text).head.state, parse(text).text.as_str()), (Progress::Active, text));
        }
    }
}
