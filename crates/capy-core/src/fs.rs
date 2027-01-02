//! File system service for the explorer: listing, mutations and bounded directory watching.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};

pub const MAX_ENTRIES: usize = 5000;
pub const MAX_WATCHED_DIRS: usize = 256;
const HIDDEN_ALWAYS: &[&str] = &[".git"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub mtime_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub truncated: bool,
}

/// Lists a directory: folders first, then natural case-insensitive order. `.git` is never shown.
pub fn list_dir(dir: &Path) -> std::io::Result<Listing> {
    let mut entries = Vec::new();
    let mut truncated = false;
    for item in std::fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        if HIDDEN_ALWAYS.contains(&name.as_str()) {
            continue;
        }
        if entries.len() >= MAX_ENTRIES {
            truncated = true;
            break;
        }
        let path = item.path();
        let is_symlink = item.file_type().map(|t| t.is_symlink()).unwrap_or(false);
        let meta = std::fs::metadata(&path).ok();
        entries.push(Entry {
            name,
            path: path.to_string_lossy().into_owned(),
            is_dir: meta.as_ref().is_some_and(|m| m.is_dir()),
            is_symlink,
            size: meta.as_ref().map_or(0, |m| m.len()),
            mtime_ms: meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as u64),
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| natural_cmp(&a.name, &b.name)));
    Ok(Listing { entries, truncated })
}

/// Case-insensitive comparison that orders digit runs numerically (file2 < file10).
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut ia, mut ib) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut n = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        n.push(c);
                        it.next();
                    }
                    n
                };
                let (na, nb) = (take(&mut ia), take(&mut ib));
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
                ia.next();
                ib.next();
            }
        }
    }
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name == "." || name == ".." || name.contains('\0') {
        return Err(format!("nombre inválido: {name:?}"));
    }
    Ok(())
}

/// Creates `parent/relative` (intermediate folders allowed, like VS Code's `a/b/c.txt`).
pub fn create(parent: &Path, relative: &str, dir: bool) -> Result<PathBuf, String> {
    for part in relative.split('/').filter(|p| !p.is_empty()) {
        validate_name(part)?;
    }
    let target = parent.join(relative.trim_matches('/'));
    if target.exists() {
        return Err(format!("ya existe: {}", target.display()));
    }
    if dir {
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    } else {
        if let Some(p) = target.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        std::fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| e.to_string())?;
    }
    Ok(target)
}

pub fn rename(from: &Path, new_name: &str) -> Result<PathBuf, String> {
    validate_name(new_name)?;
    if new_name.contains('/') {
        return Err("el nombre no puede contener /".into());
    }
    let target = from.with_file_name(new_name);
    if target.exists() && target != from {
        return Err(format!("ya existe: {}", target.display()));
    }
    std::fs::rename(from, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

pub fn trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| e.to_string())
}

/// Watches a bounded set of directories (non-recursive) and reports which one changed.
///
/// It takes one of the few inotify instances of the user only while there is something to watch. If
/// none is left, the next [`Self::set`] tries again.
pub struct DirWatcher {
    open: Box<dyn Fn() -> notify::Result<RecommendedWatcher> + Send + Sync>,
    watcher: Mutex<Option<RecommendedWatcher>>,
    watched: Mutex<Vec<PathBuf>>,
    limit: usize,
}

impl DirWatcher {
    /// `on_change(dir, path)` fires for every changed entry inside a watched directory.
    pub fn new(on_change: impl Fn(&Path, &Path) + Send + Sync + 'static) -> Self {
        Self::with_limit(MAX_WATCHED_DIRS, on_change)
    }

    /// Same as `new` with a different cap on watched directories.
    pub fn with_limit(limit: usize, on_change: impl Fn(&Path, &Path) + Send + Sync + 'static) -> Self {
        let on_change = Arc::new(on_change);
        Self::opened_by(limit, move || {
            let on_change = on_change.clone();
            notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                let Ok(event) = res else { return };
                if matches!(event.kind, notify::EventKind::Access(_)) {
                    return;
                }
                let mut seen = HashSet::new();
                for path in &event.paths {
                    if let Some(dir) = path.parent() {
                        if seen.insert(path.clone()) {
                            on_change(dir, path);
                        }
                    }
                }
            })
        })
    }

    fn opened_by(limit: usize, open: impl Fn() -> notify::Result<RecommendedWatcher> + Send + Sync + 'static) -> Self {
        Self { open: Box::new(open), watcher: Mutex::default(), watched: Mutex::default(), limit }
    }

    /// Replaces the watched set; directories beyond the limit are ignored.
    pub fn set(&self, dirs: &[PathBuf]) {
        let wanted: Vec<PathBuf> = dirs.iter().take(self.limit).cloned().collect();
        let mut watched = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        let mut slot = self.watcher.lock().unwrap_or_else(|e| e.into_inner());
        if wanted.is_empty() {
            (*slot, *watched) = (None, Vec::new());
            return;
        }
        if slot.is_none() {
            *slot = (self.open)().map_err(|e| eprintln!("capy: folders are not watched: {e}")).ok();
        }
        let Some(watcher) = slot.as_mut() else { return };
        for old in watched.iter().filter(|d| !wanted.contains(d)) {
            let _ = watcher.unwatch(old);
        }
        let mut now = Vec::new();
        for dir in wanted {
            if watched.contains(&dir) || watcher.watch(&dir, RecursiveMode::NonRecursive).is_ok() {
                now.push(dir);
            }
        }
        if now.is_empty() {
            *slot = None;
        }
        *watched = now;
    }

    pub fn count(&self) -> usize {
        self.watched.lock().map(|w| w.len()).unwrap_or(0)
    }
}

/// Distinct parent folders of `paths`, which is what watching open files needs.
pub fn parent_dirs(paths: &[String]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = paths.iter().filter_map(|p| Path::new(p).parent().map(Path::to_path_buf)).collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("capy-fs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lists_folders_first_in_natural_order_and_hides_git() {
        let dir = temp("list");
        for f in ["file10.txt", "File2.txt", "a.rs"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        for d in ["zeta", ".git"] {
            std::fs::create_dir(dir.join(d)).unwrap();
        }
        let names: Vec<_> = list_dir(&dir).unwrap().entries.into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["zeta", "a.rs", "File2.txt", "file10.txt"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn create_rename_and_reject_bad_names() {
        let dir = temp("mutate");
        let file = create(&dir, "src/lib/mod.rs", false).unwrap();
        assert!(file.is_file());
        assert!(create(&dir, "src/lib/mod.rs", false).is_err());
        assert!(create(&dir, "../escape", false).is_err());
        let renamed = rename(&file, "main.rs").unwrap();
        assert!(renamed.ends_with("src/lib/main.rs"));
        assert!(rename(&renamed, "a/b").is_err());
        assert!(create(&dir, "docs", true).unwrap().is_dir());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn watcher_reports_changed_directory_and_is_bounded() {
        let dir = temp("watch");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let watcher = DirWatcher::new(move |d, _| sink.lock().unwrap().push(d.to_path_buf()));
        watcher.set(&[dir.clone()]);
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(seen.lock().unwrap().contains(&dir));
        let many: Vec<PathBuf> = (0..MAX_WATCHED_DIRS + 5).map(|_| dir.clone()).collect();
        watcher.set(&many);
        assert!(watcher.count() <= MAX_WATCHED_DIRS);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_watcher_opens_for_its_first_folder_and_tries_again_if_it_could_not() {
        let dir = temp("retry");
        let (seen, tries) = (Arc::new(Mutex::new(0)), Arc::new(Mutex::new(0)));
        let (sink, count) = (seen.clone(), tries.clone());
        let watcher = DirWatcher::opened_by(8, move || {
            *count.lock().unwrap() += 1;
            if *count.lock().unwrap() == 1 {
                return Err(notify::Error::generic("no instance left"));
            }
            let sink = sink.clone();
            notify::recommended_watcher(move |_| *sink.lock().unwrap() += 1)
        });
        watcher.set(&[]);
        assert_eq!(*tries.lock().unwrap(), 0, "nothing to watch takes no instance");
        watcher.set(&[dir.clone()]);
        assert_eq!(watcher.count(), 0);
        watcher.set(&[dir.clone()]);
        assert_eq!((watcher.count(), *tries.lock().unwrap()), (1, 2));
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(*seen.lock().unwrap() > 0);
        for nothing in [vec![], vec![dir.join("gone")]] {
            watcher.set(&[dir.clone()]);
            watcher.set(&nothing);
            assert!(watcher.watcher.lock().unwrap().is_none(), "the instance is given back");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
