//! What is done with a whole thing of the memory (D87): changing a part of its text, taking it out
//! of what is read at the start, and, only the user, deleting it and going back to an earlier version.

use super::*;

/// The files of what is archived, next to those of its kind in the name of the folder: an earlier capy does not see them.
pub(super) const ARCHIVE: &str = "archive";
/// What `memory` takes to list them.
pub(super) const ARCHIVED: &str = "archived";
pub const MAX_ARCHIVED: usize = 5000;
const SHOWN_ARCHIVED: usize = 100;
const MAX_VERSIONS: usize = 50;
/// In its place there is another one.
pub const TAKEN: &str = "there is already another one with that name";
pub(super) const EDIT_DECISION: &str = "Edit decision: ";
pub const INSTRUCTIONS: &str = "instructions";
const INSTRUCTIONS_FILE: &str = "instructions.md";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Topic,
    Plan,
    Decision,
    Task,
    Conversation,
}

/// One thing of the memory: its kind and the name of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Thing {
    pub kind: Kind,
    pub name: String,
}

/// An earlier text of the instructions or of a topic.
#[derive(Debug, Serialize)]
pub struct Version {
    pub commit: String,
    pub at: u64,
    /// None: the user, or capy.
    pub by: Option<String>,
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// `D12`, for the file `0012`.
pub(super) fn decision_id(name: &str) -> String {
    format!("D{}", name.trim_start_matches('0'))
}

impl Thing {
    /// As the window says it.
    pub fn new(kind: &str, name: &str) -> Result<Self, String> {
        let (kind, is_plain) = match kind {
            "topic" => (Kind::Topic, check_topic(name).is_ok()),
            "plan" => (Kind::Plan, plans::check_name(name).is_ok()),
            "decision" => (Kind::Decision, is_number(name)),
            "task" => (Kind::Task, name.strip_prefix('T').is_some_and(is_number)),
            // One with a name that capy does not write would lead to another file.
            "conversation" => (Kind::Conversation, session_file(name) == format!("sessions/{name}.json")),
            _ => return Err(NOT_THERE.into()),
        };
        if is_plain { Ok(Self { kind, name: name.into() }) } else { Err(NOT_THERE.into()) }
    }

    pub fn kind(&self) -> &'static str {
        match self.kind {
            Kind::Topic => "topic",
            Kind::Plan => "plan",
            Kind::Decision => "decision",
            Kind::Task => "task",
            Kind::Conversation => "conversation",
        }
    }

    /// As an agent says it.
    pub fn id(&self) -> String {
        if self.kind == Kind::Decision { decision_id(&self.name) } else { self.name.clone() }
    }

    pub fn file(&self) -> String {
        match self.kind {
            Kind::Topic => topic_file(&self.name),
            Kind::Plan => plans::file_of(&self.name),
            Kind::Decision => decision_file(&self.name),
            Kind::Task => task_file(&self.name),
            Kind::Conversation => session_file(&self.name),
        }
    }

    fn archived_file(&self) -> String {
        let file = self.file();
        format!("{ARCHIVE}/{}", file.rsplit_once('/').map_or(file.as_str(), |(_, name)| name))
    }

    fn of_archived_file(name: &str) -> Option<Self> {
        let (name, extension) = name.rsplit_once('.')?;
        let kind = match extension {
            "carpi" => "topic",
            "md" if is_number(name) => "decision",
            "md" => "plan",
            "json" => "task",
            _ => return None,
        };
        Self::new(kind, name).ok()
    }
}

impl Memory {
    /// What an agent names: a topic, or the id of a decision or a task in capitals, as they are shown.
    fn named(&self, what: &str) -> Result<Thing, String> {
        let thing = |kind, name: &str| Ok(Thing { kind, name: name.into() });
        if what.strip_prefix('T').is_some_and(is_number) {
            return thing(Kind::Task, what);
        }
        if let Some(number) = what.strip_prefix('D').filter(|text| is_number(text)) {
            let number: u64 = number.parse().map_err(|_| NOT_THERE)?;
            let here = self.numbered("decisions", "", ".md")?;
            let archived = self.numbered(ARCHIVE, "", ".md")?;
            let found = here.iter().chain(&archived).find(|(one, _)| *one == number);
            return found.map_or(Err(format!("there is no decision {what}")), |(_, name)| thing(Kind::Decision, name));
        }
        check_topic(what)?;
        thing(if self.has_plan(what)? { Kind::Plan } else { Kind::Topic }, what)
    }

    fn is_file(&self, file: &str) -> Result<bool, String> {
        Ok(self.repo.read(file, 0)?.is_some())
    }

    pub(super) fn archived_task(&self, id: &str) -> Result<Option<Task>, String> {
        let thing = Thing { kind: Kind::Task, name: id.into() };
        if !self.is_archived(&thing)? {
            return Ok(None);
        }
        let task: Option<Task> = self.item(&thing.archived_file())?;
        Ok(task.map(|task| Task { id: id.into(), ..task }))
    }

    /// For `decide --replaces`.
    pub(super) fn decision_to_replace(&self, id: &str) -> Result<Thing, String> {
        let thing = self.named(id)?;
        if thing.kind == Kind::Decision { Ok(thing) } else { Err(format!("{id} is not a decision: give its id, like D12")) }
    }

    /// The files that change when `id` takes the place of a decision.
    pub(super) fn replaced(&self, old: &Thing, id: &str) -> Result<Vec<(String, Option<Vec<u8>>)>, String> {
        let (bytes, is_cut) = self.repo.read(&old.file(), MAX_TOPIC_BYTES)?.ok_or_else(|| format!("{} is not in the memory any more, so nothing was saved", old.id()))?;
        let page = String::from_utf8(bytes).ok().filter(|_| !is_cut).ok_or_else(|| format!("{} cannot be read, and the user has to correct it", old.id()))?;
        if self.is_file(&old.archived_file())? {
            return Err(format!("there is already another {} in the archive, so nothing was saved: the user has to delete one", old.id()));
        }
        Ok(vec![(old.archived_file(), Some(decisions::replaced_by(&page, id).into_bytes())), (old.file(), None)])
    }

    /// The plan with the name of a topic, or the opposite: an agent could not tell them apart.
    fn namesake(&self, thing: &Thing) -> Result<Option<&'static str>, String> {
        let kind = match thing.kind {
            Kind::Topic if plans::check_name(&thing.name).is_ok() => Kind::Plan,
            Kind::Plan => Kind::Topic,
            _ => return Ok(None),
        };
        let other = Thing { kind, name: thing.name.clone() };
        Ok(self.is_file(&self.place_of_thing(&other, false))?.then(|| other.kind()))
    }

    /// Only there: an earlier capy, which does not see the archive, may have given its name again.
    /// Also one that is archived. An earlier capy may have written a topic with its name: then it is the topic.
    pub(super) fn has_plan(&self, name: &str) -> Result<bool, String> {
        let plan = Thing { kind: Kind::Plan, name: name.into() };
        let is_plan = plans::check_name(name).is_ok() && (self.is_file(&plan.file())? || self.is_archived(&plan)?);
        Ok(is_plan && !self.is_file(&self.file_of_topic(name))? && !self.is_file(&Thing { kind: Kind::Topic, name: name.into() }.archived_file())?)
    }

    pub(super) fn is_archived(&self, thing: &Thing) -> Result<bool, String> {
        Ok(self.is_file(&thing.archived_file())? && !self.is_file(&self.place_of_thing(thing, false))?)
    }

    /// Where it is now.
    pub(super) fn place_of_thing(&self, thing: &Thing, archived: bool) -> String {
        match thing.kind {
            _ if archived => thing.archived_file(),
            Kind::Topic => self.file_of_topic(&thing.name),
            _ => thing.file(),
        }
    }

    /// A topic, also one that is archived.
    pub(super) fn said_by(&self, topic: &str, archived: bool) -> Result<Option<note::Said>, String> {
        if !archived {
            return self.said(topic);
        }
        let file = Thing { kind: Kind::Topic, name: topic.into() }.archived_file();
        self.repo.open(&file)?.map(|file| note::said(file, MAX_TOPIC_BYTES + 1).map_err(|e| self.unreadable(topic, &e))).transpose()
    }

    /// `edit`: another text for a part of what a topic or a decision says.
    pub(super) fn edit(&self, what: &str, old: &str, new: &str, version: &str, author: &Author) -> Result<Reply, String> {
        let thing = self.named(what)?;
        if thing.kind == Kind::Task {
            return Err("edit changes topics, plans and decisions: for a task, use task <id> --text".into());
        }
        let topic = (thing.kind == Kind::Topic).then_some(thing.name.as_str());
        let saved = self.write_on(topic, || {
            if self.is_archived(&thing)? {
                return Err(format!("{what} is archived, so nothing was saved: to change it, restore it first with archive {what} --restore"));
            }
            let gone = || format!("there is no {what}: run memory to see what there is");
            let changed = || format!("{what} changed after you read it, so nothing was saved: read it again with memory {what}");
            let mut title = format!("Edit {}", thing.name);
            let (bytes, saved) = match thing.kind {
                Kind::Topic => {
                    let said = self.said(&thing.name)?.ok_or_else(gone)?;
                    if said.version != version {
                        return Err(changed());
                    }
                    if said.is_cut {
                        return Err(format!("{what} has more than {MAX_TOPIC_BYTES} bytes, and only the user can change it"));
                    }
                    let text = String::from_utf8(said.text).map_err(|_| "its text is not valid: the user has to correct it")?;
                    let text = with_part(&text, old, new)?;
                    if text.trim().is_empty() {
                        return Err(format!("nothing would be left, so nothing was saved: to put {what} away, use archive"));
                    }
                    let known = self.whole_note(&thing.file())?;
                    let page = note::written(&thing.name, known.as_deref(), &text, note::How::Replace, &[], now_ms()).map_err(|e| format!("{what} could not be written, so nothing was saved: {e}"))?;
                    let said = note::said(Cursor::new(&page), MAX_TOPIC_BYTES + 1)?;
                    if said.is_cut || said.text.len() > MAX_TOPIC_BYTES {
                        return Err(format!("a topic takes up to {MAX_TOPIC_BYTES} bytes"));
                    }
                    (page, said.version)
                }
                _ => {
                    let (bytes, is_cut) = self.repo.read(&thing.file(), MAX_TOPIC_BYTES)?.ok_or_else(gone)?;
                    if version_of(&bytes) != version {
                        return Err(changed());
                    }
                    let page = String::from_utf8(bytes).ok().filter(|_| !is_cut).ok_or("its text is not valid: the user has to correct it")?;
                    let page = if thing.kind == Kind::Plan { plans::with_text(&page, |text| with_part(text, old, new))? } else { decisions::with_text(&page, |text| with_part(text, old, new))? };
                    if page.len() > MAX_TOPIC_BYTES {
                        return Err(format!("it takes up to {MAX_TOPIC_BYTES} bytes"));
                    }
                    title = if thing.kind == Kind::Plan { format!("Plan {}, {}", thing.name, plans::parse(&page).head.state.name()) } else { format!("{EDIT_DECISION}{}", decisions::parse(&page).title) };
                    let version = version_of(page.as_bytes());
                    (page.into_bytes(), version)
                }
            };
            Ok(Change { files: vec![(thing.file(), Some(bytes))], message: signed(&title, author), result: saved })
        })?;
        Ok(reply(format!("that part of {what} was changed; it is now version {saved}"), json!({ "what": what, "version": saved })))
    }

    /// `archive`, and its opposite. Nothing is lost: the user and the agents still read it.
    pub(super) fn archive(&self, what: &str, is_back: bool, author: &Author) -> Result<Reply, String> {
        let thing = self.named(what)?;
        self.move_thing(&thing, is_back, Some(author))?;
        let message = if is_back { format!("{what} is back in the memory") } else { format!("{what} was archived: memory does not show it at the start any more, and memory {what} still reads it. To bring it back: archive {what} --restore") };
        Ok(reply(message, json!({ "what": what, "archived": !is_back })))
    }

    /// The same for the user, who has no name here.
    pub fn archive_by_user(&self, kind: &str, name: &str, is_back: bool) -> Result<(), String> {
        self.move_thing(&Thing::new(kind, name)?, is_back, None)
    }

    fn move_thing(&self, thing: &Thing, is_back: bool, author: Option<&Author>) -> Result<(), String> {
        let id = thing.id();
        if thing.kind == Kind::Conversation {
            return Err("what an agent finished is not archived".into());
        }
        let topic = (thing.kind == Kind::Topic && !is_back).then_some(thing.name.as_str());
        self.write_on(topic, || {
            let (from, to) = if is_back { (thing.archived_file(), thing.file()) } else { (thing.file(), thing.archived_file()) };
            let bytes = self.whole_note(&from)?.ok_or_else(|| if is_back { format!("{id} is not archived") } else { format!("there is no {id}: run memory to see what there is") })?;
            if self.is_file(&to)? {
                return Err(format!("there is already another {id} {}", if is_back { "in the memory" } else { "in the archive" }));
            }
            if is_back {
                if let Some(other) = self.namesake(thing)? {
                    return Err(format!("there is already another {id} in the memory: a {other}"));
                }
                self.check_room(thing.kind)?;
            } else if self.archived_things()?.len() >= MAX_ARCHIVED {
                return Err(format!("the archive already has {MAX_ARCHIVED} things: the user can delete some"));
            }
            if thing.kind == Kind::Task {
                let task = self.task_of(&thing.name).ok().flatten();
                // Whoever has it would go on with a task that nobody sees.
                if let Some(by) = task.as_ref().filter(|task| !is_back && task.state == State::Doing).and_then(|task| task.by.as_ref()).filter(|by| author.is_some_and(|author| !by.is_same(author))) {
                    return Err(format!("{id} is being done by {} (terminal {}): if that is no longer true, set it to open first", one_line(by.name()), by.terminal));
                }
            }
            let bytes = if thing.kind == Kind::Decision && is_back { decisions::without_successor(&String::from_utf8_lossy(&bytes)).into_bytes() } else { bytes };
            let title = format!("{} {id}", if is_back { "Restore" } else { "Archive" });
            let message = author.map_or(title.clone(), |author| signed(&title, author));
            Ok(Change { files: vec![(to, Some(bytes)), (from, None)], message, result: () })
        })?;
        if thing.kind == Kind::Task {
            match self.task_of(&thing.name) {
                Ok(Some(task)) if is_back => self.follow_task(&task, None),
                _ => self.forget_progress(&thing.name),
            }
        }
        Ok(())
    }

    fn check_room(&self, kind: Kind) -> Result<(), String> {
        let (count, most, what) = match kind {
            Kind::Topic => (self.topics()?.len(), MAX_TOPICS, "topics"),
            Kind::Plan => (self.plan_names()?.len(), MAX_PLANS, "plans"),
            Kind::Decision => (self.numbered("decisions", "", ".md")?.len(), MAX_DECISIONS, "decisions"),
            Kind::Task => (self.numbered("tasks", "T", ".json")?.len(), MAX_TASKS, "tasks"),
            Kind::Conversation => return Ok(()),
        };
        if count < most { Ok(()) } else { Err(format!("the memory already has {most} {what}: archive some")) }
    }

    /// The last ones first.
    pub(super) fn archived_things(&self) -> Result<Vec<(Thing, Entry)>, String> {
        let mut all: Vec<(Thing, Entry)> = self.repo.list(ARCHIVE, "")?.into_iter().filter_map(|entry| Some((Thing::of_archived_file(&entry.name)?, entry))).collect();
        all.sort_by(|(a, one), (b, other)| other.changed.cmp(&one.changed).then_with(|| a.name.cmp(&b.name)));
        Ok(all)
    }

    /// A line that says what an archived thing is about.
    pub(super) fn about_archived(&self, thing: &Thing) -> Result<Option<String>, String> {
        let file = thing.archived_file();
        Ok(match thing.kind {
            Kind::Topic => self.repo.open(&file)?.map(|file| note::start(file, 400).map_err(|e| self.unreadable(&thing.name, &e))).transpose()?.map(|(bytes, is_cut)| view::first_line(&shown_text(bytes, is_cut))),
            Kind::Decision => self.decision_in(&file, &thing.name)?.map(|one| one_line(&one.title)),
            Kind::Plan => self.plan_in(&file)?.map(|plan| view::first_line(&plan.text)),
            _ => self.item::<Task>(&file)?.map(|task| one_line(&task.text)),
        })
    }

    /// `memory archived`.
    pub(super) fn archived(&self) -> Result<Reply, String> {
        let all = self.archived_things()?;
        let mut lines = vec![if all.is_empty() { "Nothing is archived.".to_string() } else { format!("Archived ({}), the last ones first; read one with memory and its name, bring it back with archive <name> --restore. {NOTICE}", all.len()) }];
        let mut data = vec![];
        for (thing, _) in all.iter().take(SHOWN_ARCHIVED) {
            let about: String = self.about_archived(thing).unwrap_or_else(|e| Some(format!("({e})"))).unwrap_or_default().chars().take(200).collect();
            lines.push(format!("| {} ({}): {about}", thing.id(), thing.kind()));
            data.push(json!({ "name": thing.id(), "kind": thing.kind(), "about": about }));
        }
        lines.extend(and_more(all.len(), SHOWN_ARCHIVED));
        Ok(reply(lines.join("\n"), json!({ "notice": NOTICE_DATA, "count": all.len(), "writtenByAgents": data })))
    }

    /// `memory D12`, also when it is archived.
    pub(super) fn one_decision(&self, id: &str) -> Result<Reply, String> {
        let thing = self.named(id)?;
        let is_archived = self.is_archived(&thing)?;
        let file = self.place_of_thing(&thing, is_archived);
        let (bytes, _) = self.repo.read(&file, MAX_TOPIC_BYTES)?.ok_or_else(|| format!("there is no decision {id}"))?;
        let one = self.decision_in(&file, &thing.name)?.ok_or_else(|| format!("there is no decision {id}"))?;
        let version = version_of(&bytes);
        let state = match (&one.replaced, is_archived) {
            (Some(by), _) => format!(", replaced by {by}"),
            (None, true) => ", archived".into(),
            _ => String::new(),
        };
        let message = format!("{id}{state}, version {version}. {NOTICE}\n\n{}", marked(&format!("{} ({}, {})\n{}", one.title, one.by, one.at, one.text)));
        Ok(reply(message, json!({ "notice": NOTICE_DATA, "version": version, "archived": is_archived, "writtenByAgents": one })))
    }

    /// Only the user, from the window: no command of the agents does it. It stays in the history of git.
    pub fn delete(&self, kind: &str, name: &str, archived: bool) -> Result<(), String> {
        let thing = Thing::new(kind, name)?;
        self.write(|| {
            let mut files = vec![self.place_of_thing(&thing, archived)];
            // An older capy may have written the topic again next to its note.
            if thing.kind == Kind::Topic && !archived {
                files = vec![topic_file(name), old_topic_file(name)];
            }
            let there = files.into_iter().map(|file| Ok((self.is_file(&file)?, file))).collect::<Result<Vec<_>, String>>()?;
            let files: Vec<_> = there.into_iter().filter(|(is_there, _)| *is_there).map(|(_, file)| (file, None)).collect();
            if files.is_empty() {
                return Err(NOT_THERE.into());
            }
            Ok(Change { files, message: format!("Delete {}", thing.id()), result: () })
        })?;
        if thing.kind == Kind::Task && !archived {
            self.forget_progress(name);
        }
        Ok(())
    }

    /// Brings back what the user deleted, as it was.
    pub fn undelete(&self, kind: &str, name: &str, archived: bool) -> Result<(), String> {
        let thing = Thing::new(kind, name)?;
        self.write(|| {
            let files = if archived { vec![thing.archived_file()] } else if thing.kind == Kind::Topic { vec![topic_file(name), old_topic_file(name)] } else { vec![thing.file()] };
            if files.iter().chain([&thing.archived_file(), &thing.file()]).any(|file| self.is_file(file).unwrap_or(true)) {
                return Err(TAKEN.into());
            }
            if !archived {
                if self.namesake(&thing)?.is_some() {
                    return Err(TAKEN.into());
                }
                self.check_room(thing.kind)?;
            }
            let (commit, file) = self.repo.last_deleted(&files)?.ok_or(NOT_THERE)?;
            let bytes = self.repo.file_at(&format!("{commit}^"), &file, MAX_OPEN)?.ok_or(NOT_THERE)?;
            Ok(Change { files: vec![(file, Some(bytes))], message: format!("Bring back {}", thing.id()), result: () })
        })?;
        if thing.kind == Kind::Task && !archived {
            if let Ok(Some(task)) = self.task_of(name) {
                self.follow_task(&task, None);
            }
        }
        Ok(())
    }

    /// The files that a text with versions has had, the one of now first.
    fn files_with_versions(&self, kind: &str, name: &str) -> Result<Vec<String>, String> {
        match kind {
            INSTRUCTIONS => Ok(vec![INSTRUCTIONS_FILE.into()]),
            "plan" => plans::check_name(name).map(|()| vec![plans::file_of(name)]),
            "topic" => check_topic(name).map(|()| vec![topic_file(name), old_topic_file(name)]),
            _ => Err(NOT_THERE.into()),
        }
    }

    /// The newest first. The first one is what it says now, unless the user changed it since.
    pub fn versions(&self, kind: &str, name: &str) -> Result<Vec<Version>, String> {
        let files = self.files_with_versions(kind, name)?;
        // What the user wrote by hand is a version too.
        self.write(|| Ok(Change { files: vec![], message: String::new(), result: () }))?;
        Ok(self.repo.versions(&files, MAX_VERSIONS)?.into_iter().map(|(commit, at, by)| Version { commit, at, by: by.map(|by| one_line(&by)) }).collect())
    }

    fn version_at(&self, kind: &str, name: &str, commit: &str) -> Result<(String, Vec<u8>), String> {
        if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(NOT_THERE.into());
        }
        for file in self.files_with_versions(kind, name)? {
            if let Some(bytes) = self.repo.file_at(commit, &file, MAX_OPEN)? {
                return Ok((file, bytes));
            }
        }
        Err(NOT_THERE.into())
    }

    /// What it said then.
    pub fn version(&self, kind: &str, name: &str, commit: &str) -> Result<String, String> {
        let _turn = self.repo.lock()?;
        self.repo.check_safe()?;
        let (file, bytes) = self.version_at(kind, name, commit)?;
        let bytes = if kind == "plan" { plans::parse(&String::from_utf8_lossy(&bytes)).text.into_bytes() } else { bytes };
        let said = if file.ends_with(TOPIC) { note::said(Cursor::new(&bytes), MAX_TOPIC_BYTES + 1).map(|said| (said.text, said.is_cut))? } else { (bytes, false) };
        let (mut text, is_cut) = said;
        let is_cut = is_cut || text.len() > MAX_TOPIC_BYTES;
        text.truncate(MAX_TOPIC_BYTES);
        Ok(shown_text(text, is_cut))
    }

    /// Writes again what it said then. What it says now stays as one more version.
    pub fn go_back(&self, kind: &str, name: &str, commit: &str) -> Result<(), String> {
        let topic = (kind == "topic").then_some(name);
        self.write_on(topic, || {
            let (file, bytes) = self.version_at(kind, name, commit)?;
            let (file, bytes) = match topic {
                // It may be archived or deleted meanwhile: then there would be two.
                Some(topic) if !self.is_file(&topic_file(topic))? => return Err(NOT_THERE.into()),
                Some(topic) if !file.ends_with(TOPIC) => (topic_file(topic), note::written(topic, None, &String::from_utf8_lossy(&bytes), note::How::Replace, &[], now_ms())?),
                None if kind == "plan" && !self.is_file(&file)? => return Err(NOT_THERE.into()),
                _ => (file, bytes),
            };
            let what = if kind != INSTRUCTIONS { name } else { INSTRUCTIONS };
            Ok(Change { files: vec![(file, Some(bytes))], message: format!("Go back to an earlier version of {what}"), result: () })
        })
    }
}

/// `text` with `new` where it says `old`, which has to be there once.
fn with_part(text: &str, old: &str, new: &str) -> Result<String, String> {
    if old.trim().is_empty() {
        return Err("old is empty: give the text to change, as memory shows it, without the «| » of each line".into());
    }
    let at = text.find(old).ok_or("nothing was saved: it does not say that text. Give it exactly as memory shows it, without the «| » of each line")?;
    // One that overlaps it counts too.
    let next = at + text[at..].chars().next().map_or(1, char::len_utf8);
    if text[next..].contains(old) {
        return Err("nothing was saved: it says that text more than once. Give a longer part, with what is around it".into());
    }
    Ok(format!("{}{new}{}", &text[..at], &text[at + old.len()..]))
}
