//! The tasks that the agents of a Space share (D70, D88). Everything besides the text and the state is
//! optional; an earlier capy keeps the fields that it does not know.

use super::*;
use std::collections::{HashMap, HashSet};

const SHOWN_DONE: usize = 20;
const MAX_STEPS: usize = 30;
const MAX_AFTER: usize = 20;
/// Takes a field away.
pub(super) const NONE: &str = "none";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Open,
    Doing,
    Done,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Doing => "doing",
            Self::Done => "done",
        }
    }

    fn named(name: &str) -> Option<Self> {
        [Self::Open, Self::Doing, Self::Done].into_iter().find(|state| state.name() == name)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Step {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Task {
    /// The name of its file.
    #[serde(skip)]
    pub id: String,
    pub text: String,
    pub state: State,
    /// Who does it, or did it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Author>,
    #[serde(default)]
    pub updated: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// The ids of those that have to be done before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    /// The fields that the user added to a task stay.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Task {
    pub fn is_doing(&self, author: &Author) -> bool {
        self.state == State::Doing && self.by.as_ref().is_some_and(|by| by.is_same(author))
    }
}

/// What an agent asks to change in a task. None or empty: it stays.
#[derive(Default)]
pub(super) struct Asked<'a> {
    pub state: Option<&'a str>,
    pub text: Option<&'a str>,
    pub plan: Option<&'a str>,
    pub after: Vec<&'a str>,
    pub branch: Option<&'a str>,
    pub pr: Option<&'a str>,
    pub steps: Vec<&'a str>,
    pub step: Option<&'a str>,
    pub result: Option<&'a str>,
}

impl<'a> Asked<'a> {
    pub fn of(args: &'a Map<String, Value>) -> Self {
        let text = |name: &str| args.get(name).and_then(Value::as_str);
        let many = |name: &str| args.get(name).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        Self { state: text("state"), text: text("text"), plan: text("plan"), after: many("after"), branch: text("branch"), pr: text("pr"), steps: many("steps"), step: text("step"), result: text("result") }
    }

    fn is_empty(&self) -> bool {
        self.after.is_empty() && self.steps.is_empty() && [self.state, self.text, self.plan, self.branch, self.pr, self.step, self.result].iter().all(Option::is_none)
    }

    /// What only the one that has the task can tell.
    fn is_progress(&self) -> bool {
        !self.steps.is_empty() || [self.branch, self.pr, self.step, self.result].iter().any(Option::is_some)
    }
}

pub(super) fn is_id(text: &str) -> bool {
    text.strip_prefix('T').is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

impl Memory {
    pub(super) fn tasks(&self, is_next: bool, plan: Option<&str>) -> Result<Reply, String> {
        let (mut all, broken) = self.task_list()?;
        let waiting = self.waiting(&all)?;
        if let Some(plan) = plan {
            all.retain(|task| task.plan.as_deref() == Some(plan));
        }
        if is_next {
            all.retain(|task| task.state == State::Open && !waiting.contains_key(&task.id));
        }
        let (list, omitted) = listed(&all);
        let title = match (all.is_empty(), is_next) {
            (true, true) => "No task can be started now: see all with tasks.".to_string(),
            (true, false) => "No tasks yet: add one with task <text>.".to_string(),
            (false, true) => format!("Tasks that can be started now; take one with task <id> --state doing. {NOTICE}"),
            (false, false) => format!("Tasks. {NOTICE}"),
        };
        let mut lines = vec![title];
        lines.extend(list.iter().map(|task| shown(task)));
        if omitted > 0 {
            lines.push(format!("({omitted} older done ones are omitted)"));
        }
        lines.extend(broken);
        let data = json!({ "notice": NOTICE_DATA, "omitted": omitted, "writtenByAgents": list.iter().map(|task| data(task, false)).collect::<Vec<_>>() });
        Ok(reply(lines.join("\n"), data))
    }

    /// An id shows or changes a task; any other text adds one.
    pub(super) fn task(&self, task: &str, asked: &Asked, author: &Author) -> Result<Reply, String> {
        let id = task.to_ascii_uppercase();
        let is_known = is_id(&id);
        let known = || self.task_of(&id)?.ok_or_else(|| self.why_no_task(&id));
        if is_known && asked.is_empty() {
            if let Some(task) = self.archived_task(&id)? {
                let mut reply = answer_of(&task);
                reply.message = format!("{id} is archived:\n{}", reply.message);
                return Ok(reply);
            }
            return Ok(answer_of(&known()?));
        }
        if !is_known && asked.text.is_some() {
            return Err("give the text of a new task once: task \"<text>\". With an id, like T3, text changes what it says".into());
        }
        let saved = self.write(|| {
            let mut saved = if is_known { known()? } else { self.new_task(task)? };
            self.change_task(&mut saved, asked, author)?;
            let message = signed(&format!("Task {}, {}: {}", saved.id, saved.state.name(), one_line(&saved.text)), author);
            Ok(Change { files: vec![(task_file(&saved.id), Some(pretty(&saved)))], message, result: saved })
        })?;
        self.follow_task(&saved, Some(author));
        Ok(answer_of(&saved))
    }

    fn why_no_task(&self, id: &str) -> String {
        let thing = keep::Thing { kind: keep::Kind::Task, name: id.into() };
        if self.is_archived(&thing).unwrap_or(false) { format!("{id} is archived: bring it back with archive {id} --restore") } else { format!("there is no task {id}") }
    }

    fn new_task(&self, text: &str) -> Result<Task, String> {
        let numbers = self.numbered("tasks", "T", ".json")?;
        if numbers.len() >= MAX_TASKS {
            return Err(format!("the memory already has {MAX_TASKS} tasks: archive old ones"));
        }
        // Someone may still have the id of one that is gone.
        let last = |numbers: &[(u64, String)]| numbers.last().map_or(0, |(last, _)| *last);
        let next = last(&numbers).max(last(&self.numbered(keep::ARCHIVE, "T", ".json")?)).max(self.repo.last_given("tasks")?).saturating_add(1);
        // Before the task exists, and in its turn: a failed write only skips a number.
        self.repo.note_given("tasks", next)?;
        Ok(Task { id: format!("T{next}"), text: text.into(), state: State::Open, by: None, updated: now(), plan: None, after: vec![], branch: None, pr: None, steps: vec![], result: None, other: Map::new() })
    }

    fn change_task(&self, task: &mut Task, asked: &Asked, author: &Author) -> Result<(), String> {
        let id = task.id.clone();
        let other = task.by.clone().filter(|by| task.state != State::Open && !by.is_same(author));
        if let Some(by) = other.filter(|_| asked.is_progress()) {
            return Err(format!("only who has {id} tells how it goes: it is of {} (terminal {})", one_line(by.name()), by.terminal));
        }
        if let Some(state) = asked.state.and_then(State::named) {
            move_task(task, state, author)?;
        }
        if task.state == State::Open && (asked.step.is_some() || asked.result.is_some_and(|result| result != NONE)) {
            return Err(format!("nobody is doing {id}: take it first with task {id} --state doing"));
        }
        let changed = |field: &mut Option<String>, value: Option<&str>| {
            if let Some(value) = value {
                *field = (value != NONE).then(|| value.trim().into());
            }
        };
        if let Some(text) = asked.text {
            task.text = one_line(text);
        }
        if let Some(plan) = asked.plan.filter(|plan| *plan != NONE) {
            if plans::check_name(plan).is_err() || self.repo.read(&plans::file_of(plan), 0)?.is_none() {
                return Err(format!("there is no plan {}: plan lists them", one_line(plan)));
            }
        }
        changed(&mut task.plan, asked.plan);
        changed(&mut task.branch, asked.branch);
        changed(&mut task.pr, asked.pr);
        changed(&mut task.result, asked.result);
        if !asked.after.is_empty() {
            task.after = self.after_of(&id, &asked.after)?;
        }
        if !asked.steps.is_empty() {
            if asked.steps.len() > MAX_STEPS {
                return Err(format!("a task takes up to {MAX_STEPS} steps"));
            }
            // Those that stay keep their mark.
            let done: HashSet<String> = task.steps.iter().filter(|step| step.done).map(|step| step.text.clone()).collect();
            let steps = asked.steps.iter().filter(|step| **step != NONE).map(|step| one_line(step));
            task.steps = steps.map(|text| Step { done: done.contains(&text), text }).collect();
        }
        if let Some(numbers) = asked.step {
            for number in numbers.split(',') {
                let number: usize = number.trim().parse().map_err(|_| "step takes the numbers of the steps that are done, like 2 or 1,2".to_string())?;
                let count = task.steps.len();
                let step = number.checked_sub(1).and_then(|at| task.steps.get_mut(at)).ok_or_else(|| format!("{id} has {count} steps, and no number {number}"))?;
                step.done = true;
            }
        }
        task.updated = now();
        Ok(())
    }

    /// The tasks that go before `id`, without a cycle.
    fn after_of(&self, id: &str, asked: &[&str]) -> Result<Vec<String>, String> {
        let mut after: Vec<String> = vec![];
        for one in asked.iter().filter(|one| !one.eq_ignore_ascii_case(NONE)) {
            let one = one.to_ascii_uppercase();
            if !is_id(&one) || self.task_of(&one)?.is_none() {
                return Err(format!("there is no task {}: after takes ids, like T3", one_line(&one)));
            }
            if !after.contains(&one) {
                after.push(one);
            }
        }
        if after.len() > MAX_AFTER {
            return Err(format!("a task waits for up to {MAX_AFTER} others"));
        }
        let (all, _) = self.task_list()?;
        let before: HashMap<&str, &[String]> = all.iter().map(|task| (task.id.as_str(), task.after.as_slice())).collect();
        let (mut left, mut seen): (Vec<&str>, HashSet<&str>) = (after.iter().map(String::as_str).collect(), HashSet::new());
        while let Some(one) = left.pop() {
            if one == id {
                return Err(format!("nothing was saved: {id} would wait for itself, because one of those tasks already waits for it"));
            }
            if seen.insert(one) {
                left.extend(before.get(one).into_iter().flat_map(|more| more.iter().map(String::as_str)));
            }
        }
        Ok(after)
    }

    pub(super) fn task_of(&self, id: &str) -> Result<Option<Task>, String> {
        let task: Option<Task> = self.item(&task_file(id))?;
        Ok(task.map(|task| Task { id: id.into(), ..task }))
    }

    /// The tasks, and what is wrong with those that the user left broken: they do not hide the rest.
    pub(super) fn task_list(&self) -> Result<(Vec<Task>, Vec<String>), String> {
        let (mut tasks, mut broken) = (vec![], vec![]);
        for (_, id) in self.numbered("tasks", "T", ".json")? {
            match self.task_of(&id) {
                Ok(task) => tasks.extend(task),
                Err(e) => broken.push(e),
            }
        }
        Ok((tasks, broken))
    }

    /// The tasks that cannot start, with those that they wait for. One that is archived or gone holds
    /// nobody; one that cannot be read does, since it may not be done.
    fn waiting(&self, all: &[Task]) -> Result<HashMap<String, Vec<String>>, String> {
        let done: HashSet<&str> = all.iter().filter(|task| task.state == State::Done).map(|task| task.id.as_str()).collect();
        let there: HashSet<String> = self.numbered("tasks", "T", ".json")?.into_iter().map(|(_, id)| id).collect();
        let for_what = |task: &Task| task.after.iter().filter(|id| there.contains(*id) && !done.contains(id.as_str())).cloned().collect::<Vec<_>>();
        Ok(all.iter().map(|task| (task.id.clone(), for_what(task))).filter(|(_, before)| !before.is_empty()).collect())
    }

    /// For `report done`: what this agent still has in progress, or nothing.
    pub fn still_doing(&self, author: &Author) -> String {
        let Ok((tasks, _)) = self.task_list() else { return String::new() };
        let mine: Vec<String> = tasks.iter().filter(|task| task.is_doing(author)).map(|task| task.id.clone()).collect();
        match mine.as_slice() {
            [] => String::new(),
            all => format!("\n(You still have in progress: {}. End each one with task <id> --state done --result <what came out>, or free it with --state open)", all.join(", ")),
        }
    }
}

/// Only one agent has a task. Anyone may open it again, since the one that had it may be gone.
fn move_task(task: &mut Task, state: State, author: &Author) -> Result<(), String> {
    let other = task.by.as_ref().filter(|by| task.state != State::Open && !by.is_same(author));
    if let Some(by) = other.filter(|_| state != State::Open) {
        let what = if task.state == State::Done { "was already done by" } else { "is being done by" };
        return Err(format!("{} {what} {} (terminal {}) since {}; if that is no longer true, set it to open first", task.id, one_line(by.name()), by.terminal, one_line(&task.updated)));
    }
    task.state = state;
    task.by = (state != State::Open).then(|| author.clone());
    Ok(())
}

fn who_has(task: &Task) -> String {
    task.by.as_ref().filter(|_| task.state != State::Open).map_or(String::new(), |by| format!(", {} in terminal {}", one_line(by.name()), by.terminal))
}

/// How far it is, when its steps say it.
pub(super) fn percent(task: &Task) -> Option<u8> {
    (ready(task) * 100).checked_div(task.steps.len()).and_then(|percent| u8::try_from(percent).ok())
}

pub(super) fn next_step(task: &Task) -> String {
    task.steps.iter().find(|step| !step.done).map(|step| one_line(&step.text)).unwrap_or_default()
}

fn ready(task: &Task) -> usize {
    task.steps.iter().filter(|step| step.done).count()
}

/// Those to do and the last ones that are done, and how many are left out.
pub(super) fn listed(all: &[Task]) -> (Vec<&Task>, usize) {
    let (done, left): (Vec<&Task>, Vec<&Task>) = all.iter().partition(|task| task.state == State::Done);
    let omitted = done.len().saturating_sub(SHOWN_DONE);
    (left.into_iter().chain(done.into_iter().skip(omitted)).collect(), omitted)
}

pub(super) fn shown(task: &Task) -> String {
    let mut more: Vec<String> = vec![];
    more.extend(task.plan.as_ref().map(|plan| format!("plan {plan}")));
    more.extend((task.state != State::Done && !task.after.is_empty()).then(|| format!("after {}", task.after.join(", "))));
    more.extend((!task.steps.is_empty()).then(|| format!("{}/{} steps", ready(task), task.steps.len())));
    more.extend(task.branch.as_ref().map(|branch| format!("branch {branch}")));
    more.extend(task.pr.as_ref().map(|pr| format!("PR {pr}")));
    let more = if more.is_empty() { String::new() } else { format!(" ({})", one_line(&more.join("; "))) };
    format!("| {} [{}{}] {}{more}", one_line(&task.id), task.state.name(), who_has(task), one_line(&task.text))
}

/// `is_whole`: with what its steps and its result say, which a list of many has no room for.
pub(super) fn data(task: &Task, is_whole: bool) -> Value {
    let mut data = json!({ "id": one_line(&task.id), "state": task.state, "text": one_line(&task.text), "by": task.by, "updated": one_line(&task.updated) });
    let more = json!({ "plan": task.plan, "after": task.after, "branch": task.branch, "pr": task.pr, "steps": task.steps, "result": task.result });
    let more = if is_whole { more } else { json!({ "plan": task.plan, "after": task.after, "branch": task.branch, "pr": task.pr, "stepsDone": (!task.steps.is_empty()).then(|| ready(task)), "stepsInAll": (!task.steps.is_empty()).then_some(task.steps.len()) }) };
    // Only those that it has, so a list stays short.
    let has = |value: &Value| !value.is_null() && value.as_array().is_none_or(|list| !list.is_empty());
    if let (Some(data), Value::Object(more)) = (data.as_object_mut(), more) {
        data.extend(more.into_iter().filter(|(_, value)| has(value)));
    }
    data
}

fn answer_of(task: &Task) -> Reply {
    let mut lines = vec![shown(task)];
    lines.extend(task.steps.iter().enumerate().map(|(at, step)| format!("|   {}. [{}] {}", at + 1, if step.done { "x" } else { " " }, one_line(&step.text))));
    lines.extend(task.result.as_ref().map(|result| marked(&format!("Result: {result}"))));
    lines.push(format!("({NOTICE})"));
    reply(lines.join("\n"), json!({ "notice": NOTICE_DATA, "writtenByAgents": data(task, true) }))
}
