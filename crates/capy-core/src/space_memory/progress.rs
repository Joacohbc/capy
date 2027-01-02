//! How far each task in progress is, for the user to see. It changes often, so it is no commit: one
//! file next to the memories has those of all the Spaces, and its change is the event.

use super::*;

const FILE: &str = "tasks";
const MAX: usize = 500;
const MAX_BYTES: usize = 1024 * 1024;

/// What an agent told last. Whether it is still so, its task says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Told {
    space: String,
    task: String,
    percent: u8,
    text: String,
    by: Author,
}

/// For the window.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TaskProgress {
    pub space: String,
    pub task: String,
    pub percent: u8,
    /// What it is doing now.
    pub text: String,
    pub agent: Option<String>,
    pub guest: Option<String>,
    pub terminal: u64,
    /// Its terminal is open, and not another one with its number. Of a guest, also its invitation.
    pub open: bool,
}

pub(super) fn store_of(root: &Path) -> Repo {
    Repo::new(root.with_file_name("agent-bus").join("progress"), PathBuf::new())
}

fn read(store: &Repo) -> Vec<Told> {
    let kept = read_plain(&store.beside(FILE), MAX_BYTES).ok().flatten();
    kept.and_then(|(bytes, _)| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Of all the Spaces, and the file that changes with each news. The user may have changed a task by
/// hand, so each one is as its file says now.
pub fn progress_of_tasks(root: &Path, open: impl FnOnce() -> Result<Vec<Open>, String>) -> Result<(PathBuf, Vec<TaskProgress>), String> {
    let store = store_of(root);
    // To hear of the first one.
    store.make_root()?;
    let all = read(&store);
    // Most of the time nobody tells any, and the daemon is not asked.
    let open = if all.is_empty() { vec![] } else { open()? };
    let guests = if all.iter().any(|one| one.by.guest.is_some()) { bus::guests_now(&bus_of(root), &open) } else { vec![] };
    let shown = |told: Told| {
        let space = Some(&told.space).filter(|id| crate::space_state::valid_id(id))?;
        let id = Some(&told.task).filter(|id| tasks::is_id(id))?;
        let (bytes, _) = Repo::new(root.join(space), PathBuf::new()).read(&task_file(id), MAX_FILE).ok()??;
        let task: Task = serde_json::from_slice(&bytes).ok()?;
        let by = told.by;
        let is_open = open.contains(&(by.terminal, by.started)) && by.guest.as_ref().is_none_or(|name| guests.contains(&(name.clone(), by.terminal)));
        task.is_doing(&by).then(|| {
            let (percent, text) = tasks::percent(&task).map_or((told.percent, told.text), |percent| (percent, tasks::next_step(&task)));
            TaskProgress { space: told.space, task: told.task, percent, text, agent: by.agent, guest: by.guest, terminal: by.terminal, open: is_open }
        })
    };
    Ok((store.beside(FILE), all.into_iter().filter_map(shown).collect()))
}

impl Memory {
    /// `how` gets what was told last of a task, and gives what there is to tell now.
    fn change_progress(&self, task: &str, how: impl FnOnce(Option<Told>) -> Option<Told>) -> Result<(), String> {
        let _turn = self.progress.lock()?;
        let before = read(&self.progress);
        let (mine, mut all): (Vec<Told>, Vec<Told>) = before.iter().cloned().partition(|one| one.space == self.space.id && one.task == task);
        all.extend(how(mine.into_iter().next()));
        let extra = all.len().saturating_sub(MAX);
        all.drain(..extra);
        if all == before {
            return Ok(());
        }
        self.progress.write_beside(FILE, &serde_json::to_vec(&all).map_err(|e| e.to_string())?)
    }

    fn told(&self, task: &str, by: &Author, percent: u8, text: String) -> Told {
        Told { space: self.space.id.clone(), task: task.into(), percent, text, by: by.clone() }
    }

    /// After a task changed. Only a picture of the work for the user: if it cannot be written, the
    /// task is still right.
    pub(super) fn follow_task(&self, task: &Task, author: Option<&Author>) {
        // The same conversation may go on in another terminal than the one where it took the task.
        let by = author.filter(|author| task.is_doing(author)).or(task.by.as_ref()).filter(|_| task.state == State::Doing);
        let _ = self.change_progress(&task.id, |known| {
            let by = by?;
            if let Some(percent) = tasks::percent(task) {
                return Some(self.told(&task.id, by, percent, tasks::next_step(task)));
            }
            known.filter(|known| known.by.is_same(by))
        });
    }

    pub(super) fn forget_progress(&self, task: &str) {
        let _ = self.change_progress(task, |_| None);
    }

    /// `progress`: of the task that the caller has in progress.
    pub(super) fn tell_progress(&self, value: &str, text: &str, task: Option<&str>, author: &Author) -> Result<Reply, String> {
        if value == "done" {
            return Err("the progress ends with its task: task <id> --state done --result <what came out>".into());
        }
        let percent = value.strip_suffix('%').unwrap_or(value).parse::<u8>().ok().filter(|percent| *percent <= 100).ok_or("progress needs a number from 0 to 100")?;
        let (all, _) = self.task_list()?;
        let mine: Vec<&Task> = all.iter().filter(|task| task.is_doing(author)).collect();
        let ids = || mine.iter().map(|task| task.id.as_str()).collect::<Vec<_>>().join(", ");
        let wanted = task.map(str::to_ascii_uppercase);
        let task = match (&wanted, mine.as_slice()) {
            (_, []) => return Err("the progress is of a task, and you have none in progress. Add one and take it with task \"<what you are doing>\" --state doing, or take one that is there with task <id> --state doing".into()),
            (Some(id), _) => mine.iter().find(|task| task.id == *id).ok_or_else(|| format!("you do not have {} in progress, but {}", one_line(id), ids()))?,
            (None, [one]) => one,
            (None, _) => return Err(format!("you have several tasks in progress: tell which one with --task ({})", ids())),
        };
        if !task.steps.is_empty() {
            return Err(format!("{0} has steps, and its progress comes from them: when one is ready, task {0} --step <its number>", task.id));
        }
        self.change_progress(&task.id, |_| Some(self.told(&task.id, author, percent, one_line(text))))?;
        Ok(reply(format!("{} is at {percent}%", task.id), json!({ "task": task.id, "percent": percent })))
    }
}
