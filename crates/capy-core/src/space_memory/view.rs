//! The memory of a Space for the panel of the user: what there is, and what each thing says. It only
//! reads, so nothing waits for who is writing.

use super::*;

/// The newest decisions and conversations of the list; the rest are counted.
const LISTED: usize = 200;
const MAX_PICTURE: u64 = 20 * 1024 * 1024;

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    pub topics: Vec<Listed>,
    pub decisions: Vec<Listed>,
    pub more_decisions: usize,
    pub tasks: Vec<Listed>,
    pub conversations: Vec<Listed>,
    pub more_conversations: usize,
}

#[derive(Debug, Serialize)]
pub struct Listed {
    /// The one of its file, which [`Memory::shown`] takes.
    pub name: String,
    /// A line that says what it is about.
    pub about: String,
    /// The agent of a task or a conversation.
    pub by: Option<String>,
    /// Of a task: `open`, `doing` or `done`.
    pub state: Option<&'static str>,
    /// When its file changed.
    pub at: u64,
    /// It cannot be read, and the user has to correct it.
    pub broken: bool,
}

#[derive(Debug, Serialize)]
pub struct Shown {
    pub path: PathBuf,
    pub at: u64,
    /// What its kind has: the text of a topic, the fields of the rest.
    pub data: Value,
}

impl Listed {
    fn new(entry: &Entry) -> Self {
        Self { name: entry.name.clone(), about: String::new(), by: None, state: None, at: unix(entry.changed), broken: false }
    }

    /// One that cannot be read does not hide the rest. None: it was removed meanwhile.
    fn read<T>(mut self, item: Result<Option<T>, String>, fill: impl FnOnce(&mut Self, T)) -> Option<Self> {
        match item {
            Ok(None) => return None,
            Ok(Some(item)) => fill(&mut self, item),
            Err(why) => (self.about, self.broken) = (one_line(&why), true),
        }
        Some(self)
    }
}

impl Memory {
    pub fn contents(&self) -> Result<Contents, String> {
        let (decisions, more_decisions) = self.newest("decisions", "", ".md")?;
        let (tasks, _) = self.newest("tasks", "T", ".json")?;
        let (talks, more_conversations) = self.talks(LISTED)?;
        let mut topics = [self.repo.list("memory", TOPIC)?, self.repo.list("memory", OLD_TOPIC)?].concat();
        topics.retain(|entry| check_topic(&entry.name).is_ok());
        topics.sort_by(|a, b| a.name.cmp(&b.name).then(b.changed.cmp(&a.changed)));
        topics.dedup_by(|a, b| a.name == b.name);
        let mut contents = Contents {
            topics: topics.iter().filter_map(|entry| Listed::new(entry).read(self.start_of(&entry.name).map(Some), |listed, start| listed.about = first_line(&start))).collect(),
            decisions: decisions.iter().filter_map(|entry| Listed::new(entry).read(self.decision(&entry.name), |listed, one| (listed.about, listed.by) = (one_line(&one.title), Some(one.by).filter(|by| !by.is_empty())))).collect(),
            more_decisions,
            tasks: tasks.iter().filter_map(|entry| Listed::new(entry).read(self.task_of(&entry.name), |listed, one| (listed.about, listed.by, listed.state) = (one_line(&one.text), one.by.as_ref().map(|by| by.name().into()), Some(one.state.name())))).collect(),
            conversations: talks.into_iter().filter_map(|(entry, talk)| Listed::new(&entry).read(talk, |listed, one| (listed.about, listed.by) = (one.last_said().map(first_line).unwrap_or_default(), one.agent))).collect(),
            more_conversations,
        };
        // What is left to do first, and in each group the newest.
        contents.tasks.sort_by_key(|task| task.state == Some("done"));
        Ok(contents)
    }

    /// The last `most` conversations that say what they did, and how many are left: those are not
    /// read, so one of an earlier capy without words counts.
    pub(super) fn talks(&self, most: usize) -> Result<(Vec<(Entry, Result<Option<Conversation>, String>)>, usize), String> {
        let mut left = self.sessions()?;
        let mut talks = Vec::new();
        while talks.len() < most {
            let Some(entry) = left.pop() else { break };
            let talk = self.item::<Conversation>(&session_path(&entry));
            if !matches!(&talk, Ok(None)) && !matches!(&talk, Ok(Some(talk)) if talk.last_said().is_none()) {
                talks.push((entry, talk));
            }
        }
        Ok((talks, left.len()))
    }

    /// The files `<prefix><number>` of a folder, the last one first, and how many are left out. All
    /// the tasks fit.
    fn newest(&self, folder: &str, prefix: &str, extension: &str) -> Result<(Vec<Entry>, usize), String> {
        let number = |entry: &Entry| entry.name.strip_prefix(prefix).filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())).and_then(|text| text.parse::<u64>().ok());
        let mut all: Vec<(u64, Entry)> = self.repo.list(folder, extension)?.into_iter().filter_map(|entry| Some((number(&entry)?, entry))).collect();
        all.sort_by_key(|(number, _)| std::cmp::Reverse(*number));
        let most = if folder == "tasks" { MAX_TASKS } else { LISTED };
        let more = all.len().saturating_sub(most);
        all.truncate(most);
        Ok((all.into_iter().map(|(_, entry)| entry).collect(), more))
    }

    /// One of [`Contents`], whole.
    pub fn shown(&self, kind: &str, name: &str) -> Result<Shown, String> {
        let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let there = |data: Result<Option<Value>, String>| data?.ok_or_else(|| NOT_THERE.to_string());
        let as_value = |item: Option<Map<String, Value>>| item.map(Value::Object);
        let (path, data) = match kind {
            "topic" => {
                check_topic(name)?;
                let path = self.existing("memory", &self.file_of_topic(name))?;
                let said = self.said(name)?.ok_or(NOT_THERE)?;
                (path, json!({ "text": shown_text(said.text, said.is_cut), "cut": said.is_cut, "isNote": self.file_of_topic(name).ends_with(TOPIC) }))
            }
            "decision" if is_number(name) => {
                let path = self.existing("decisions", &decision_file(name))?;
                (path, there(self.decision(name).map(|one| one.map(|one| json!(one))))?)
            }
            "task" if name.strip_prefix('T').is_some_and(is_number) => (self.existing("tasks", &task_file(name))?, there(self.item(&task_file(name)).map(as_value))?),
            // One with a name that capy does not write would lead to another file.
            "conversation" if session_file(name) == format!("sessions/{name}.json") => {
                // The page trusts its fields; what it shows is the file, with those that capy does not know.
                self.item::<Conversation>(&session_file(name))?;
                (self.existing("sessions", &session_file(name))?, there(self.item(&session_file(name)).map(as_value))?)
            }
            _ => return Err(NOT_THERE.into()),
        };
        let at = path.symlink_metadata().and_then(|meta| meta.modified()).map(unix).unwrap_or_default();
        Ok(Shown { path, at, data })
    }

    /// A picture that the text of a topic shows, by its name in the note.
    pub fn picture(&self, topic: &str, name: &str) -> Result<Vec<u8>, String> {
        check_topic(topic)?;
        let file = self.repo.open(&topic_file(topic))?.ok_or(NOT_THERE)?;
        note::picture(file, name, MAX_PICTURE)?.ok_or_else(|| NOT_THERE.into())
    }
}

/// Without the marks of Markdown at its start.
fn first_line(text: &str) -> String {
    let without_marks = |line: &str| {
        let mut line = line.trim();
        // The asterisks of a bold text stay: the page reads them.
        while let Some(rest) = line.strip_prefix('>').or_else(|| line.trim_start_matches('#').strip_prefix(' ')).or_else(|| line.strip_prefix("- ")).or_else(|| line.strip_prefix("* ")) {
            line = rest.trim_start();
        }
        line.to_string()
    };
    let line = text.lines().map(without_marks).find(|line| !line.trim_matches(['-', '*', ' ']).is_empty());
    one_line(&line.unwrap_or_default())
}
