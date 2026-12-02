//! File index per root (respecting .gitignore) with nucleo fuzzy matching, cached briefly.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::{Deserialize, Serialize};

pub const MAX_PATHS: usize = 200_000;
pub const MAX_RESULTS: usize = 200;
const STALE_AFTER: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hit {
    pub path: String,
    pub relative: String,
    pub score: u32,
    /// Matched char indices within `relative`.
    pub positions: Vec<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Results {
    pub hits: Vec<Hit>,
    pub total: usize,
    pub truncated: bool,
}

struct Cached {
    root: PathBuf,
    built: Instant,
    paths: Vec<String>,
    truncated: bool,
}

/// Holds the most recent root's index; switching spaces rebuilds (one index in memory at a time).
#[derive(Default)]
pub struct FileIndex {
    cache: Mutex<Option<Cached>>,
}

pub fn walk(root: &Path) -> (Vec<String>, bool) {
    let mut paths = Vec::new();
    let walker = ignore::WalkBuilder::new(root).hidden(false).git_ignore(true).git_global(true).parents(true).filter_entry(|e| e.file_name() != ".git").build();
    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        if paths.len() >= MAX_PATHS {
            return (paths, true);
        }
        if let Ok(rel) = entry.path().strip_prefix(root) {
            paths.push(rel.to_string_lossy().into_owned());
        }
    }
    (paths, false)
}

impl FileIndex {
    pub fn search(&self, root: &Path, query: &str) -> Results {
        let mut guard = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let fresh = guard.as_ref().is_some_and(|c| c.root == root && c.built.elapsed() < STALE_AFTER);
        if !fresh {
            let (paths, truncated) = walk(root);
            *guard = Some(Cached { root: root.to_path_buf(), built: Instant::now(), paths, truncated });
        }
        let cached = guard.as_ref().expect("index just built");
        let total = cached.paths.len();
        let hits = if query.trim().is_empty() { recent_like(&cached.paths, root) } else { rank(&cached.paths, query, root) };
        Results { hits, total, truncated: cached.truncated }
    }

    pub fn invalidate(&self) {
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn hit(root: &Path, relative: &str, score: u32, positions: Vec<u32>) -> Hit {
    Hit { path: root.join(relative).to_string_lossy().into_owned(), relative: relative.to_owned(), score, positions }
}

fn recent_like(paths: &[String], root: &Path) -> Vec<Hit> {
    let mut shallow: Vec<&String> = paths.iter().collect();
    shallow.sort_by_key(|p| (p.matches('/').count(), p.len()));
    shallow.into_iter().take(MAX_RESULTS).map(|p| hit(root, p, 0, vec![])).collect()
}

pub fn rank(paths: &[String], query: &str, root: &Path) -> Vec<Hit> {
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut buf = Vec::new();
    let mut scored: Vec<(u32, &String)> = paths
        .iter()
        .filter_map(|p| pattern.score(Utf32Str::new(p, &mut buf), &mut matcher).map(|s| (s, p)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.len().cmp(&b.1.len())));
    scored
        .into_iter()
        .take(MAX_RESULTS)
        .map(|(score, p)| {
            let mut positions = Vec::new();
            pattern.indices(Utf32Str::new(p, &mut buf), &mut matcher, &mut positions);
            positions.sort_unstable();
            positions.dedup();
            hit(root, p, score, positions)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_gitignore_and_ranks_file_names() {
        let root = std::env::temp_dir().join(format!("capy-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for f in ["src/main.rs", "src/layout/model.js", "target/debug/main.rs", "docs/maintenance.md", ".git/HEAD"] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        std::fs::write(root.join(".gitignore"), "target/\n").unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let index = FileIndex::default();
        let results = index.search(&root, "mainrs");
        let names: Vec<_> = results.hits.iter().map(|h| h.relative.as_str()).collect();
        assert_eq!(names.first(), Some(&"src/main.rs"));
        assert!(!names.iter().any(|n| n.starts_with("target/") || n.starts_with(".git/")));
        assert_eq!(index.search(&root, "").total, 4);
        assert!(!results.hits[0].positions.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
