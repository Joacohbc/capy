//! Continuing an agent's work in another Space of the same machine (D44): what its repository
//! would leave behind, shown before the agent resumes its conversation there. Agents keep their
//! history on the machine they ran on, so work never moves between machines here.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::git;

/// Files and commits listed by name; the rest are counted.
pub const MAX_LISTED: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Repository root; `None` when `cwd` is not inside one (the rest is then empty).
    pub root: Option<String>,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Changed or untracked paths, at most [`MAX_LISTED`]; `dirty_total` counts them all.
    pub dirty: Vec<String>,
    pub dirty_total: u32,
    /// Commits on no remote (`<hash> <subject>`), at most [`MAX_LISTED`].
    pub unpushed: Vec<String>,
}

pub fn summarize(cwd: &Path) -> Result<Summary, String> {
    let Some(status) = git::status(cwd)? else { return Ok(Summary::default()) };
    let root = Path::new(&status.root);
    Ok(Summary {
        root: Some(status.root.clone()),
        branch: status.branch.clone(),
        upstream: status.upstream.clone(),
        ahead: status.ahead,
        behind: status.behind,
        dirty_total: status.entries.len() as u32,
        dirty: status.entries.iter().take(MAX_LISTED).map(|e| e.path.clone()).collect(),
        unpushed: if status.has_head { git::unpushed(root, MAX_LISTED)? } else { Vec::new() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// A temporary folder removed when the test ends.
    struct Tmp(std::path::PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    impl std::ops::Deref for Tmp {
        type Target = std::path::Path;
        fn deref(&self) -> &std::path::Path {
            &self.0
        }
    }

    fn repo(name: &str) -> Tmp {
        let dir = std::env::temp_dir().join(format!("capy-handoff-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| assert!(Command::new("git").args(args).current_dir(&dir).status().unwrap().success());
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.name", "t"]);
        git(&["config", "user.email", "t@t"]);
        git(&["config", "commit.gpgsign", "false"]);
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "first"]);
        git(&["remote", "add", "origin", "https://example.invalid/r.git"]);
        Tmp(dir)
    }

    #[test]
    fn outside_a_repository_the_summary_is_empty() {
        let dir = Tmp(std::env::temp_dir().join(format!("capy-handoff-plain-{}", std::process::id())));
        std::fs::create_dir_all(&*dir).unwrap();
        assert_eq!(summarize(&dir).unwrap(), Summary::default());
    }

    #[test]
    fn a_clean_repository_has_no_dirty_files_and_lists_commits_on_no_remote() {
        let dir = repo("clean");
        let s = summarize(&dir).unwrap();
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.dirty_total, 0);
        assert_eq!(s.unpushed.len(), 1);
        assert!(s.unpushed[0].ends_with(" first"));
    }

    #[test]
    fn a_dirty_repository_lists_changed_and_untracked_files() {
        let dir = repo("dirty");
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        let s = summarize(&dir).unwrap();
        assert_eq!(s.dirty_total, 2);
        assert_eq!(s.dirty, vec!["a.txt".to_owned(), "new.txt".to_owned()]);
    }

    #[test]
    fn without_remotes_nothing_is_unpushed_and_a_file_named_head_is_no_ref() {
        let dir = repo("local-only");
        assert!(Command::new("git").args(["remote", "remove", "origin"]).current_dir(&*dir).status().unwrap().success());
        std::fs::write(dir.join("HEAD"), "x").unwrap();
        let s = summarize(&dir).unwrap();
        assert!(s.unpushed.is_empty(), "nowhere to push: {:?}", s.unpushed);
        assert_eq!(s.dirty_total, 1);
    }
}
