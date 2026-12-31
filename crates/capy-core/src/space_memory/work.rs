//! What an agent left in the repository of the project, for its entry in the memory of the Space.

use crate::exec;
use std::path::Path;
use std::time::Duration;

pub const MAX_FILES: usize = 50;
const MAX_NAME: usize = 300;
const TIME: Duration = Duration::from_secs(3);

#[derive(Debug, Default, PartialEq)]
pub struct Work {
    pub branch: Option<String>,
    pub commit: Option<String>,
    /// Changed and new files, from the root of the repository.
    pub files: Vec<String>,
    /// How many more there are.
    pub more: usize,
}

/// Empty outside of a repository. No program that the repository configures runs (`core.fsmonitor` and
/// the filters, which git uses to compare files): an agent in a sandbox may have prepared the folder.
pub fn work_of(folder: &Path) -> Work {
    let Some(root) = crate::git::repo_root(folder) else { return Work::default() };
    let run = |settings: &[String], args: &[&str]| {
        let mut argv: Vec<String> = ["git", "--no-optional-locks", "-c", "core.fsmonitor=false"].map(String::from).into();
        argv.extend(settings.iter().flat_map(|setting| ["-c".into(), setting.clone()]));
        argv.extend(args.iter().map(|arg| arg.to_string()));
        exec::run(&argv, root.to_str(), TIME).ok().map(|out| out.stdout).filter(|out| !out.is_empty())
    };
    let filters = run(&[], &["config", "--null", "--name-only", "--get-regexp", r"^filter\."]).unwrap_or_default();
    let filters: Option<Vec<String>> = filters.split_terminator('\0').map(without_filter).collect();
    let git = |args: &[&str]| run(filters.as_deref()?, args);
    let line = |args: &[&str]| run(&[], args).map(|out| out.trim_end().to_string());
    let commit = line(&["rev-parse", "--quiet", "--verify", "HEAD"]);
    let tracked = match commit {
        Some(_) => git(&["diff-index", "--name-only", "--ignore-submodules", "-z", "HEAD", "--"]),
        None => git(&["ls-files", "-z"]),
    };
    let added = git(&["ls-files", "--others", "--exclude-standard", "-z"]);
    // Each name ends in a zero: one that does not was cut.
    let names = |out: &Option<String>| -> Vec<String> { out.iter().flat_map(|out| out.split_inclusive('\0')).filter_map(|name| Some(name.strip_suffix('\0')?.to_string())).collect() };
    let mut files = names(&tracked);
    files.extend(names(&added));
    let more = files.len().saturating_sub(MAX_FILES);
    files.truncate(MAX_FILES);
    let short = |name: String| if name.chars().count() > MAX_NAME { name.chars().take(MAX_NAME).chain(['…']).collect() } else { name };
    Work { branch: line(&["symbolic-ref", "--quiet", "--short", "HEAD"]), commit, files: files.into_iter().map(short).collect(), more }
}

/// The setting that turns off one of a filter. None for a name that `-c` would read as another one.
fn without_filter(key: &str) -> Option<String> {
    (!key.contains(['=', '\n'])).then(|| format!("{key}="))
}
