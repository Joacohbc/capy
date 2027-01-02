//! Where a project keeps its documentation (D86): a folder of its repository, or the topics of the
//! memory. Never both, so that nothing is said twice.

use super::{marked, one_line, shown_text};
use crate::config::ConfigStore;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};

const FOLDER: &str = ".docs";
const MAX_DEPTH: usize = 5;
/// Files and folders that are looked at, in all.
const MAX_SEEN: usize = 5000;
const MAX_FILES: usize = 200;
const SHOWN: usize = 25;
/// A title is at the start.
const HEAD: u64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Repo,
    Capy,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DocFile {
    /// From the root of the repository.
    pub path: String,
    pub title: String,
}

/// The documentation of one repository.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Docs {
    /// What the user chooses for: the main folder of the repository, also from another worktree.
    pub repo: PathBuf,
    /// The checkout that the caller is in. Its files are those of its branch.
    pub root: PathBuf,
    pub folder: String,
    /// The one that the user wrote for this repository.
    pub own_folder: Option<String>,
    pub place: Place,
    /// What the user chose for this repository, if anything.
    pub chosen: Option<Place>,
    pub exists: bool,
    /// Why the folder that the user named cannot be used. Then the place is capy.
    pub problem: Option<String>,
    pub files: Vec<DocFile>,
    pub more: usize,
}

/// None: the folder is not in a repository.
pub fn docs_of(start: &Path, config: &ConfigStore) -> Option<Docs> {
    let root = start.ancestors().find(|dir| dir.join(".git").exists())?.to_path_buf();
    let repo = main_folder(&root);
    let own = object(config, "projects").remove(&*repo.to_string_lossy()).and_then(|own| own.as_object().cloned()).unwrap_or_default();
    let usual = object(config, "settings");
    let named = |value: Option<&Value>| value.and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()).map(String::from);
    let place = |value: Option<&Value>| match value.and_then(Value::as_str) {
        Some("repo") => Some(Place::Repo),
        Some("capy") => Some(Place::Capy),
        _ => None,
    };
    let own_folder = named(own.get("docsFolder"));
    let folder = own_folder.clone().or_else(|| named(usual.get("memory.docsFolder"))).unwrap_or_else(|| FOLDER.into());
    let folder = folder.trim_end_matches('/').to_string();
    let chosen = place(own.get("docs"));
    let problem = check_folder(&root, &folder).err();
    let exists = problem.is_none() && root.join(&folder).is_dir();
    let asked = chosen.or_else(|| place(usual.get("memory.docs")));
    let wanted = asked.unwrap_or(if exists { Place::Repo } else { Place::Capy });
    let place = if problem.is_some() { Place::Capy } else { wanted };
    let (files, more) = if exists && place == Place::Repo { files_in(&root, &folder) } else { (vec![], 0) };
    Some(Docs { repo, root, folder, own_folder, place, chosen, exists, problem: problem.filter(|_| asked != Some(Place::Capy)), files, more })
}

/// What the configuration says; a broken file counts as an empty one, like in the window.
fn object(config: &ConfigStore, name: &str) -> Map<String, Value> {
    let text = config.read(name).ok().flatten().unwrap_or_default();
    serde_json::from_str(&crate::theme::strip_jsonc(&text)).unwrap_or_default()
}

/// A linked worktree has the same choice as the folder that it comes from.
fn main_folder(root: &Path) -> PathBuf {
    let line = |path: PathBuf| fs::read_to_string(path).ok().map(|text| text.trim_end().to_string());
    let linked = || {
        let git = root.join(line(root.join(".git"))?.strip_prefix("gitdir: ")?);
        let common = git.join(line(git.join("commondir"))?).canonicalize().ok()?;
        (common.file_name()? == ".git").then(|| common.parent().map(Path::to_path_buf))?
    };
    linked().or_else(|| root.canonicalize().ok()).unwrap_or_else(|| root.to_path_buf())
}

/// Only a folder inside of the repository, also through its links.
fn check_folder(root: &Path, folder: &str) -> Result<(), String> {
    let outside = || format!("{} is not a folder inside of the repository", one_line(folder));
    let parts: Vec<Component> = Path::new(folder).components().collect();
    if parts.is_empty() || !parts.iter().all(|part| matches!(part, Component::Normal(name) if *name != ".git")) {
        return Err(outside());
    }
    let real = root.canonicalize().map_err(|_| outside())?;
    // What does not exist yet is in the closest folder that does.
    let path = real.join(folder);
    let closest = path.ancestors().find(|dir| dir.symlink_metadata().is_ok()).ok_or_else(outside)?;
    let closest = closest.canonicalize().map_err(|_| outside())?;
    let inside = closest.strip_prefix(&real).map_err(|_| outside())?;
    let is_open = closest.is_dir() && !inside.components().any(|part| part.as_os_str() == ".git");
    if is_open { Ok(()) } else { Err(outside()) }
}

/// The Markdown files of a folder, without following links, and how many more there are.
fn files_in(root: &Path, folder: &str) -> (Vec<DocFile>, usize) {
    let mut left = vec![(root.join(folder), 0)];
    let (mut found, mut seen) = (vec![], 0);
    while let Some((dir, depth)) = left.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_SEEN {
                left.clear();
                break;
            }
            let (Ok(kind), path) = (entry.file_type(), entry.path()) else { continue };
            let is_hidden = entry.file_name().as_encoded_bytes().starts_with(b".") || entry.file_name() == "node_modules";
            if kind.is_dir() && !is_hidden && depth < MAX_DEPTH {
                left.push((path, depth + 1));
            } else if kind.is_file() && !is_hidden && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("md")) {
                found.push(path);
            }
        }
    }
    found.sort();
    let more = found.len().saturating_sub(MAX_FILES);
    found.truncate(MAX_FILES);
    let file = |path: PathBuf| DocFile { title: title_of(&path), path: path.strip_prefix(root).unwrap_or(&path).to_string_lossy().into_owned() };
    (found.into_iter().map(file).collect(), more)
}

fn title_of(path: &Path) -> String {
    let mut start = Vec::new();
    let _ = fs::File::open(path).and_then(|file| file.take(HEAD).read_to_end(&mut start));
    let start = shown_text(start, true);
    let title = start.lines().find_map(|line| line.strip_prefix("# ")).unwrap_or_default();
    one_line(title).trim().chars().take(100).collect()
}

impl Docs {
    pub fn is_in_repo(&self) -> bool {
        self.place == Place::Repo
    }

    /// For the start of `memory`.
    pub(super) fn lines(&self) -> Vec<String> {
        if let Some(problem) = &self.problem {
            return vec![format!("Documentation of this project: in topics, because {problem}; tell the user.")];
        }
        if !self.is_in_repo() {
            return vec!["Documentation of this project: in the topics below, and not in the repository.".into()];
        }
        let count = self.files.len() + self.more;
        let mut lines = vec![format!("Documentation of this project ({count}): in its repository, in {}/. Read and change those files there, in your branch, and not as topics:", one_line(&self.folder))];
        lines.extend(self.files.iter().take(SHOWN).map(|file| marked(&one_line(&if file.title.is_empty() { file.path.clone() } else { format!("{}: {}", file.path, file.title) }))));
        lines.extend(super::and_more(count, SHOWN));
        if !self.exists {
            lines.push("(the folder does not exist yet: create it with your first file)".into());
        }
        lines
    }

    pub(super) fn data(&self) -> Value {
        json!({ "place": self.place, "folder": self.root.join(&self.folder), "files": self.files.len() + self.more, "problem": self.problem })
    }

    /// For what an agent wants to save here and belongs in the repository.
    pub(super) fn refusal(&self, what: &str) -> String {
        format!("the documentation of this project is in its repository, so nothing was saved here: write {what} in a file of {}, next to what it is about", self.root.join(&self.folder).display())
    }
}

impl Docs {
    /// Writes a topic as files of the documentation: its text, and next to it what it has attached.
    /// It never replaces a file. Returns the one with the text, and all of them. In Spanish: only the user asks for it.
    pub(super) fn add(&self, topic: &str, text: &str, assets: &[(String, Vec<u8>)]) -> Result<(PathBuf, Written), String> {
        if !self.is_in_repo() {
            return Err("La documentación de este proyecto no está en su repositorio".into());
        }
        let beside = format!("{}/assets/{topic}", self.folder);
        for folder in [&self.folder, &beside] {
            check_folder(&self.root, folder).map_err(|_| format!("{folder} no es una carpeta dentro del repositorio"))?;
        }
        let mut text = text.replace("](assets/", &format!("](assets/{topic}/"));
        for (name, _) in assets {
            let address = name.replace('%', "%25").replace(' ', "%20").replace('(', "%28").replace(')', "%29");
            text = text.replace(&format!("](assets/{topic}/{name}"), &format!("](assets/{topic}/{address}"));
        }
        if !text.trim_start().starts_with("# ") {
            text = format!("# {topic}\n\n{}", text.trim_start());
        }
        let page = self.root.join(&self.folder).join(format!("{topic}.md"));
        let mut written = Written::default();
        written.file(&page, text.as_bytes())?;
        for (name, bytes) in assets {
            written.file(&self.root.join(&beside).join(name), bytes)?;
        }
        Ok((page, written))
    }
}

/// Files that were just made, with their folders, which go away if what comes next fails.
#[derive(Default)]
pub(super) struct Written {
    files: Vec<PathBuf>,
    folders: Vec<PathBuf>,
    is_kept: bool,
}

impl Written {
    pub fn keep(mut self) {
        self.is_kept = true;
    }

    fn file(&mut self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let failed = |e: std::io::Error| match e.kind() {
            ErrorKind::AlreadyExists => format!("Ya existe {}, y no se reemplaza", path.display()),
            _ => format!("No se pudo escribir {}: {e}", path.display()),
        };
        let missing: Vec<&Path> = path.ancestors().skip(1).take_while(|dir| !dir.is_dir()).collect();
        for folder in missing.into_iter().rev() {
            fs::create_dir(folder).map_err(failed)?;
            self.folders.push(folder.into());
        }
        // It does not follow a link either.
        let mut file = fs::File::options().write(true).create_new(true).open(path).map_err(failed)?;
        self.files.push(path.into());
        file.write_all(bytes).and_then(|()| file.sync_all()).map_err(failed)
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        for file in self.files.iter().filter(|_| !self.is_kept) {
            let _ = fs::remove_file(file);
        }
        // Only the empty ones go away.
        for folder in self.folders.iter().rev().filter(|_| !self.is_kept) {
            let _ = fs::remove_dir(folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::process::Command;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!("capy-docs-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("repo/.git")).unwrap();
            fs::create_dir_all(dir.join("repo/src")).unwrap();
            Self(dir.canonicalize().unwrap())
        }
        fn config(&self) -> ConfigStore {
            ConfigStore::new(self.0.join("config"))
        }
        fn docs(&self) -> Docs {
            docs_of(&self.0.join("repo/src"), &self.config()).unwrap()
        }
        fn write(&self, file: &str, text: &str) {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fn choose(&self, value: Value) {
            self.config().set_key("projects", &self.0.join("repo").to_string_lossy(), value).unwrap();
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn without_a_choice_it_is_in_the_repository_if_its_folder_exists() {
        let dir = Dir::new();
        assert!(docs_of(&dir.0, &dir.config()).is_none(), "not a repository");
        assert_eq!((dir.docs().place, dir.docs().exists), (Place::Capy, false));
        assert!(!dir.0.join("repo/.docs").exists(), "nothing is created");
        dir.write("repo/.docs/api.md", "intro\n# The API\n");
        dir.write("repo/.docs/deep/b.MD", "no title");
        dir.write("repo/.docs/data.json", "{}");
        dir.write("repo/.docs/.hidden/c.md", "# No");
        let docs = dir.docs();
        assert_eq!((docs.place, docs.chosen, docs.folder.as_str()), (Place::Repo, None, ".docs"));
        assert_eq!(docs.files, [DocFile { path: ".docs/api.md".into(), title: "The API".into() }, DocFile { path: ".docs/deep/b.MD".into(), title: String::new() }]);
        let said = docs.lines().join("\n");
        assert!(said.contains("in .docs/") && said.contains("| .docs/api.md: The API") && said.contains("(2)"), "{said}");
    }

    #[test]
    fn the_choice_for_the_repository_wins_over_the_usual_one() {
        let dir = Dir::new();
        dir.write("repo/.docs/a.md", "# A");
        dir.write("config/settings.json", "{ // mine\n \"memory.docs\": \"capy\" }");
        assert_eq!(dir.docs().place, Place::Capy);
        dir.choose(json!({ "docs": "repo" }));
        assert_eq!((dir.docs().place, dir.docs().chosen), (Place::Repo, Some(Place::Repo)));
        dir.write("config/settings.json", "{ \"memory.docsFolder\": \"docs/\" }");
        let docs = dir.docs();
        assert_eq!((docs.place, docs.exists, docs.folder.as_str()), (Place::Repo, false, "docs"));
        assert!(docs.lines().join("\n").contains("does not exist yet"));
        dir.choose(json!({ "docs": "repo", "docsFolder": ".docs" }));
        assert!(dir.docs().exists, "its own folder wins too");
        dir.write("config/projects.json", "{ broken");
        assert_eq!(dir.docs().chosen, None);
    }

    #[test]
    fn only_a_folder_inside_of_the_repository_is_used() {
        let dir = Dir::new();
        dir.write("outside/secret.md", "# Secret");
        symlink(dir.0.join("outside"), dir.0.join("repo/link")).unwrap();
        symlink(dir.0.join("repo/.git"), dir.0.join("repo/git")).unwrap();
        for folder in ["../outside", "/etc", ".", ".git", "src/../../outside", "link", "link/new", "git", ".git/new"] {
            dir.choose(json!({ "docs": "repo", "docsFolder": folder }));
            let docs = dir.docs();
            assert!(docs.place == Place::Capy && docs.problem.is_some() && docs.files.is_empty(), "{folder}");
            dir.choose(json!({ "docsFolder": folder }));
            assert!(dir.docs().place == Place::Capy && dir.docs().problem.is_some(), "{folder}, without a place");
            dir.choose(json!({ "docs": "capy", "docsFolder": folder }));
            assert_eq!(dir.docs().problem, None, "nobody uses it");
        }
        dir.write("repo/.docs/a.md", "# A");
        symlink(dir.0.join("outside"), dir.0.join("repo/.docs/more")).unwrap();
        symlink(dir.0.join("outside/secret.md"), dir.0.join("repo/.docs/b.md")).unwrap();
        dir.choose(json!({ "docs": "repo" }));
        assert_eq!(dir.docs().files.len(), 1, "a link is not followed");
    }

    #[test]
    fn a_worktree_has_the_choice_of_its_repository_and_its_own_files() {
        let dir = Dir::new();
        let (repo, tree) = (dir.0.join("main"), dir.0.join("tree"));
        let git = |args: &[&str]| assert!(Command::new("git").env_remove("GIT_DIR").env_remove("GIT_WORK_TREE").env_remove("GIT_INDEX_FILE").env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1").args(["-c", "user.name=u", "-c", "user.email=u@u"]).args(args).output().unwrap().status.success(), "{args:?}");
        git(&["init", "-q", repo.to_str().unwrap()]);
        git(&["-C", repo.to_str().unwrap(), "commit", "-q", "--allow-empty", "-m", "x"]);
        git(&["-C", repo.to_str().unwrap(), "worktree", "add", "-q", tree.to_str().unwrap()]);
        dir.write("tree/docs/only-here.md", "# Here");
        dir.config().set_key("projects", repo.to_str().unwrap(), json!({ "docs": "repo", "docsFolder": "docs" })).unwrap();
        let docs = docs_of(&tree, &dir.config()).unwrap();
        assert_eq!((&docs.repo, &docs.root, docs.files.len()), (&repo, &tree, 1));
        assert!(docs_of(&repo, &dir.config()).unwrap().files.is_empty());
        symlink(&repo, dir.0.join("other-name")).unwrap();
        assert_eq!(docs_of(&dir.0.join("other-name"), &dir.config()).unwrap().chosen, Some(Place::Repo), "the same one by another path");
    }
}
