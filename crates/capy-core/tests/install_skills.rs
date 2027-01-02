//! `install.sh` skills flow and `package-skills.sh`, each in a temporary home and repo.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    root: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("capy-{tag}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        TempDir { root: fs::canonicalize(&root).unwrap() }
    }

    fn path(&self) -> &Path {
        &self.root
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn repo() -> PathBuf {
    fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap()
}

struct Run {
    status: std::process::ExitStatus,
    stdout: String,
    stderr: String,
}

impl Run {
    fn all(&self) -> String {
        let mut text = self.stdout.clone();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&self.stderr);
        text
    }

    fn assert_success(&self, what: &str) {
        assert!(self.status.success(), "{what} failed with {:?}:\n{}", self.status.code(), self.all());
    }
}

fn run_process(cmd: &mut Command) -> Run {
    let out = cmd.output().expect("run command");
    Run {
        status: out.status,
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn write_exec(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Fixture {
    dir: TempDir,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        Self::with_home("home")
    }

    fn with_home(home_name: &str) -> Self {
        let dir = TempDir::new("install-skills");
        let home = dir.path().join(home_name);
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(dir.path().join("release")).unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        write_exec(&bin.join("gh"), "#!/bin/sh\necho \"$*\" >> \"$TMPDIR/gh.log\"\nif [ \"$1\" = auth ]; then exit 0; fi\ndir=\nwhile [ \"$#\" -gt 0 ]; do\n  if [ \"$1\" = --dir ]; then shift; dir=$1; fi\n  shift\ndone\ncp \"$TMPDIR\"/release/* \"$dir/\"\n");
        write_exec(&bin.join("curl"), "#!/bin/sh\necho \"$*\" >> \"$TMPDIR/curl.log\"\nexit 1\n");
        write_exec(&bin.join("pgrep"), "#!/bin/sh\nexit 1\n");
        // The releases of these tests are for x86_64, whatever machine runs them.
        write_exec(&bin.join("uname"), "#!/bin/sh\nif [ \"$1\" = -m ]; then echo x86_64; else echo Linux; fi\n");
        write_exec(&bin.join("update-desktop-database"), "#!/bin/sh\nexit 0\n");
        write_exec(&bin.join("gtk-update-icon-cache"), "#!/bin/sh\nexit 0\n");
        Fixture { dir, home }
    }

    fn tmp(&self) -> &Path {
        self.dir.path()
    }

    fn bin(&self) -> PathBuf {
        self.tmp().join("bin")
    }

    fn release(&self) -> PathBuf {
        self.tmp().join("release")
    }

    fn data(&self) -> PathBuf {
        self.home.join(".local/share")
    }

    fn agent_folder(&self, agent: &str) -> PathBuf {
        self.home.join(agent).join("skills")
    }

    fn fresh_build(&self, name: &str) -> PathBuf {
        let build = self.tmp().join("build");
        let release = self.release();
        let _ = fs::remove_dir_all(&build);
        let _ = fs::remove_dir_all(&release);
        fs::create_dir_all(&release).unwrap();
        let top = build.join(name);
        fs::create_dir_all(&top).unwrap();
        top
    }

    fn pack(&self, name: &str) {
        let release = self.release();
        let archive = release.join(format!("{name}.tar.gz"));
        let out = Command::new("tar").arg("-czf").arg(&archive).arg("-C").arg(self.tmp().join("build")).arg(name).output().unwrap();
        assert!(out.status.success(), "tar failed: {}", String::from_utf8_lossy(&out.stderr));
        let sum = Command::new("sha256sum").arg(format!("{name}.tar.gz")).current_dir(&release).output().unwrap();
        assert!(sum.status.success(), "sha256sum failed: {}", String::from_utf8_lossy(&sum.stderr));
        fs::write(release.join(format!("{name}.tar.gz.sha256")), sum.stdout).unwrap();
    }

    fn desktop_release(&self, skills: Option<&[(&str, &str)]>) {
        let name = "capy-9.9.9-linux-x86_64";
        let top = self.fresh_build(name);
        for bin in ["capy", "capyd", "capy-web"] {
            write_exec(&top.join(bin), "#!/bin/sh\nexit 0\n");
        }
        fs::create_dir_all(top.join("dist")).unwrap();
        fs::write(top.join("dist/index.html"), "<!doctype html>\n").unwrap();
        write_exec(&top.join("uninstall.sh"), "#!/bin/sh\nexit 0\n");
        if let Some(skills) = skills {
            for (name, content) in skills {
                let folder = top.join("skills").join(name);
                fs::create_dir_all(&folder).unwrap();
                fs::write(folder.join("SKILL.md"), content).unwrap();
            }
        }
        self.pack(name);
    }

    fn web_release(&self) {
        let name = "capy-web-9.9.9-linux-x86_64";
        let top = self.fresh_build(name);
        for bin in ["capy-web", "capyd"] {
            write_exec(&top.join(bin), "#!/bin/sh\nexit 0\n");
        }
        fs::create_dir_all(top.join("dist")).unwrap();
        fs::write(top.join("dist/index.html"), "<!doctype html>\n").unwrap();
        fs::create_dir_all(top.join("skills/alpha")).unwrap();
        fs::write(top.join("skills/alpha/SKILL.md"), "alpha web\n").unwrap();
        self.pack(name);
    }

    fn run_script_with_path(&self, script: &Path, args: &[&str], path: &str) -> Run {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg(script).args(args).env_clear().env("HOME", &self.home).env("TMPDIR", self.tmp()).env("PATH", path);
        run_process(&mut cmd)
    }

    fn install(&self, args: &[&str]) -> Run {
        self.install_with_path(args, &format!("{}:/usr/bin:/bin", self.bin().display()))
    }

    fn install_with_path(&self, args: &[&str], path: &str) -> Run {
        self.run_script_with_path(&repo().join("install.sh"), args, path)
    }
}

fn snapshot(folder: &Path) -> Vec<(String, String)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                out.push((rel, format!("link:{}", fs::read_link(&path).unwrap().display())));
            } else if meta.is_dir() {
                out.push((rel, "dir".into()));
                walk(root, &path, out);
            } else {
                let bytes = fs::read(&path).unwrap();
                out.push((rel, format!("file:{}", String::from_utf8_lossy(&bytes))));
            }
        }
    }
    let mut out = Vec::new();
    if folder.is_dir() {
        walk(folder, folder, &mut out);
    }
    out.sort();
    out
}

fn has_line(output: &str, line: &str) {
    assert!(output.lines().any(|l| l == line), "missing exact line `{line}` in output:\n{output}");
}

fn mentions_path(output: &str, path: &Path) -> bool {
    let needle = path.to_string_lossy();
    output.match_indices(needle.as_ref()).any(|(i, _)| {
        let next = output[i + needle.len()..].chars().next();
        !matches!(next, Some(c) if c.is_alphanumeric() || c == '-' || c == '_' || c == '.')
    })
}

fn assert_skill(home: &Path, name: &str, expected: &str, output: &str) {
    let path = home.join(".local/share/capy/skills").join(name).join("SKILL.md");
    let actual = fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}\noutput:\n{output}", path.display()));
    assert_eq!(actual, expected, "unexpected contents of {}\noutput:\n{output}", path.display());
}

fn assert_link(home: &Path, agent: &str, skill: &str) {
    let link = home.join(agent).join("skills").join(skill);
    let target = format!("{}/.local/share/capy/skills/{skill}", home.display());
    let actual = fs::read_link(&link).unwrap_or_else(|e| panic!("cannot read link {}: {e}", link.display()));
    assert_eq!(actual.to_string_lossy(), target, "link {} points to {}", link.display(), actual.display());
}

fn link_all_except(bin: &Path, skip: &[&str]) {
    for dir in ["/usr/bin", "/bin"] {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if skip.contains(&name.as_ref()) || fs::symlink_metadata(bin.join(name.as_ref())).is_ok() {
                continue;
            }
            let src = entry.path();
            let is_file = fs::metadata(&src).map(|m| m.is_file()).unwrap_or(false);
            if !is_file {
                continue;
            }
            let _ = symlink(&src, bin.join(name.as_ref()));
        }
    }
}

fn run_script(script: &Path, args: &[&str], root: &Path, cwd: Option<&Path>) -> Run {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg(script).args(args).env_clear().env("HOME", root.join("home")).env("TMPDIR", root).env("PATH", "/usr/bin:/bin");
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    run_process(&mut cmd)
}

fn files_under(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if fs::symlink_metadata(&path).unwrap().is_dir() {
                walk(base, &path, out);
            } else {
                out.push(path.strip_prefix(base).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let mut out = Vec::new();
    if root.is_dir() {
        walk(root, root, &mut out);
    }
    out.sort();
    out
}

#[test]
fn fresh_install_without_option_installs_skills_but_creates_no_agent_folders() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1"), ("beta", "beta v1")]));
    let run = fx.install(&[]);
    run.assert_success("plain install");
    let out = run.all();
    assert_skill(&fx.home, "alpha", "alpha v1", &out);
    assert_skill(&fx.home, "beta", "beta v1", &out);
    assert!(!fx.home.join(".agents").exists(), "plain install created .agents:\n{out}");
    assert!(!fx.home.join(".claude").exists(), "plain install created .claude:\n{out}");
    assert!(out.contains("--skills"), "missing --skills hint:\n{out}");
}

#[test]
fn fresh_install_with_skills_links_both_agent_folders_and_omits_hint() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1"), ("beta", "beta v1")]));
    let run = fx.install(&["--skills"]);
    run.assert_success("install --skills");
    for agent in [".agents", ".claude"] {
        for skill in ["alpha", "beta"] {
            assert_link(&fx.home, agent, skill);
        }
    }
    assert!(!run.all().contains("--skills"), "unexpected --skills hint:\n{}", run.all());
}

#[test]
fn repeated_with_skills_changes_nothing_in_agent_folders() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1"), ("beta", "beta v1")]));
    fx.install(&["--skills"]).assert_success("first install --skills");
    let agents_before = snapshot(&fx.agent_folder(".agents"));
    let claude_before = snapshot(&fx.agent_folder(".claude"));
    fx.install(&["--skills"]).assert_success("second install --skills");
    assert_eq!(snapshot(&fx.agent_folder(".agents")), agents_before, "second --skills changed .agents/skills");
    assert_eq!(snapshot(&fx.agent_folder(".claude")), claude_before, "second --skills changed .claude/skills");
}

#[test]
fn new_version_drops_a_skill() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1"), ("beta", "beta v1")]));
    fx.install(&["--skills"]).assert_success("first install --skills");
    fx.desktop_release(Some(&[("alpha", "alpha v2")]));
    let run = fx.install(&["--skills"]);
    run.assert_success("update --skills");
    let out = run.all();
    assert!(!fx.data().join("capy/skills/beta").exists(), "beta skill was not removed:\n{out}");
    for agent in [".agents", ".claude"] {
        assert_link(&fx.home, agent, "alpha");
        let beta = fx.agent_folder(agent).join("beta");
        assert!(fs::symlink_metadata(&beta).is_err(), "beta link survived in {}:\n{out}", beta.display());
    }
    assert_skill(&fx.home, "alpha", "alpha v2", &out);
}

#[test]
fn a_plain_update_changes_the_link_of_a_renamed_skill_and_nothing_of_the_user() {
    let fx = Fixture::new();
    let (old, new) = ("capy-delegate", "capy-move-to-machine");
    fx.desktop_release(Some(&[(old, "v1")]));
    fx.install(&["--skills"]).assert_success("install --skills");
    let mine = fx.agent_folder(".agents").join(new);
    fs::create_dir_all(&mine).unwrap();
    fs::write(mine.join("SKILL.md"), "mine").unwrap();
    fx.desktop_release(Some(&[(new, "v2")]));
    let run = fx.install(&[]);
    run.assert_success("plain update");
    assert_link(&fx.home, ".claude", new);
    assert_eq!(snapshot(&fx.agent_folder(".claude")).len(), 1, "the old link stayed:\n{}", run.all());
    assert_eq!(fs::read_to_string(mine.join("SKILL.md")).unwrap(), "mine");
    assert!(fs::symlink_metadata(fx.agent_folder(".agents").join(old)).is_err());
    assert!(run.all().contains("is now capy-move-to-machine"), "{}", run.all());

    let other = Fixture::new();
    other.desktop_release(Some(&[(new, "v2")]));
    fs::create_dir_all(other.agent_folder(".claude")).unwrap();
    let own = other.agent_folder(".claude").join(old);
    std::os::unix::fs::symlink(other.home.join("repo/capy-delegate"), &own).unwrap();
    other.install(&[]).assert_success("with a link of the user");
    assert!(fs::read_link(&own).unwrap().ends_with("repo/capy-delegate"), "a link of the user");
    assert!(fs::symlink_metadata(other.agent_folder(".claude").join(new)).is_err());
}

#[test]
fn update_without_option_keeps_links_and_reports_missing_skill() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    fx.install(&["--skills"]).assert_success("install --skills");
    let before: Vec<_> = [".agents", ".claude"].iter().map(|agent| snapshot(&fx.agent_folder(agent))).collect();
    fx.desktop_release(Some(&[("alpha", "alpha v2"), ("beta", "beta v1")]));
    let run = fx.install(&[]);
    run.assert_success("plain update");
    let out = run.all();
    for agent in [".agents", ".claude"] {
        assert_link(&fx.home, agent, "alpha");
        let beta = fx.agent_folder(agent).join("beta");
        assert!(fs::symlink_metadata(&beta).is_err(), "plain update created beta link in {}:\n{out}", beta.display());
    }
    let after: Vec<_> = [".agents", ".claude"].iter().map(|agent| snapshot(&fx.agent_folder(agent))).collect();
    assert_eq!(after, before, "plain update changed agent folders:\n{out}");
    assert_skill(&fx.home, "alpha", "alpha v2", &out);
    assert!(out.contains("--skills"), "missing --skills hint:\n{out}");
}

#[test]
fn old_files_that_cannot_be_deleted_do_not_stop_the_install() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    fx.install(&["--skills"]).assert_success("first install");
    let mode = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    mode(&fx.data().join("capy/skills/alpha"), 0o555);
    fx.desktop_release(Some(&[("alpha", "alpha v2"), ("beta", "beta v1")]));
    let run = fx.install(&["--skills"]);
    for entry in fs::read_dir(fx.data().join("capy")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".skills.old.")) {
        mode(&entry.path().join("alpha"), 0o755);
    }
    run.assert_success("second install");
    assert_skill(&fx.home, "alpha", "alpha v2", &run.all());
    assert_link(&fx.home, ".claude", "beta");
    fx.install(&[]).assert_success("third install");
    let left: Vec<_> = fs::read_dir(fx.data().join("capy")).unwrap().flatten().map(|e| e.file_name()).filter(|n| n.to_string_lossy().starts_with('.')).collect();
    assert!(left.is_empty(), "leftovers: {left:?}");
}

#[test]
fn an_older_release_does_not_bring_back_an_uninstaller_that_ignores_the_links() {
    let fx = Fixture::new();
    let installed = fx.data().join("capy/uninstall.sh");
    fx.desktop_release(None);
    fx.install(&[]).assert_success("old release");
    assert!(installed.is_file());
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    fx.install(&["--skills"]).assert_success("new release");
    fs::write(&installed, "the one that knows the links").unwrap();
    fx.desktop_release(None);
    fx.install(&[]).assert_success("old release again");
    assert_eq!(fs::read_to_string(&installed).unwrap(), "the one that knows the links");
}

#[test]
fn archive_without_skills_keeps_installed_skills() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    fx.install(&[]).assert_success("first install");
    fx.desktop_release(None);
    let run = fx.install(&[]);
    run.assert_success("install archive without skills");
    assert_skill(&fx.home, "alpha", "alpha v1", &run.all());
}

#[test]
fn archive_without_skills_with_skills_option_reports_and_exits_zero() {
    let fx = Fixture::new();
    fx.desktop_release(None);
    let run = fx.install(&["--skills"]);
    run.assert_success("install --skills without skills");
    assert!(run.all().contains("this version has no skills"), "missing message:\n{}", run.all());
    assert!(!fx.home.join(".agents").exists(), "--skills created .agents");
    assert!(!fx.home.join(".claude").exists(), "--skills created .claude");
}

#[test]
fn cannot_write_agent_folder_warns_and_continues() {
    let fx = Fixture::new();
    fs::write(fx.home.join(".agents"), "keep me\n").unwrap();
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    let run = fx.install(&["--skills"]);
    run.assert_success("install --skills with unwritable folder");
    let folder = fx.agent_folder(".agents");
    assert!(run.all().contains(&format!("cannot write {}", folder.display())), "missing warning for {}:\n{}", folder.display(), run.all());
    assert_link(&fx.home, ".claude", "alpha");
    assert_eq!(fs::read_to_string(fx.home.join(".agents")).unwrap(), "keep me\n");
}

#[test]
fn a_read_only_agent_folder_warns_and_stays_as_it_is() {
    let fx = Fixture::new();
    let locked = fx.agent_folder(".agents");
    fs::create_dir_all(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(locked.join("probe"), "").is_ok() {
        return; // root writes anywhere
    }
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    let run = fx.install(&["--skills"]);
    run.assert_success("install --skills with a read-only folder");
    has_line(&run.all(), &format!("capy: cannot write {}: no skills were linked there", locked.display()));
    assert!(snapshot(&locked).is_empty());
    assert_link(&fx.home, ".claude", "alpha");
}

#[test]
fn a_broken_link_that_cannot_be_removed_does_not_stop_the_rest() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1"), ("beta", "beta v1")]));
    fx.install(&["--skills"]).assert_success("first install");
    write_exec(&fx.bin().join("rm"), "#!/bin/sh\ncase \"$*\" in *.agents/skills/beta) exit 1 ;; esac\nexec /usr/bin/rm \"$@\"\n");
    fx.desktop_release(Some(&[("alpha", "alpha v2"), ("gamma", "gamma v1")]));
    let run = fx.install(&["--skills"]);
    run.assert_success("install --skills with a link that stays");
    has_line(&run.all(), &format!("capy: could not remove {}", fx.agent_folder(".agents").join("beta").display()));
    assert!(fs::symlink_metadata(fx.agent_folder(".claude").join("beta")).is_err());
    for agent in [".agents", ".claude"] {
        assert_link(&fx.home, agent, "gamma");
    }
}

#[test]
fn a_wrong_checksum_changes_nothing() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    fx.install(&["--skills"]).assert_success("first install");
    let before = snapshot(&fx.home);
    fx.desktop_release(Some(&[("alpha", "alpha v2"), ("beta", "beta v1")]));
    let name = "capy-9.9.9-linux-x86_64.tar.gz";
    fs::write(fx.release().join(format!("{name}.sha256")), format!("{}  {name}\n", "0".repeat(64))).unwrap();
    let run = fx.install(&["--skills"]);
    assert!(!run.status.success(), "installed a wrong archive:\n{}", run.all());
    assert_eq!(snapshot(&fx.home), before, "{}", run.all());
}

#[test]
fn what_an_interrupted_install_left_is_not_installed() {
    let fx = Fixture::new();
    let stale = fx.data().join("capy/.skills.new/stale");
    fs::create_dir_all(&stale).unwrap();
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    let run = fx.install(&[]);
    run.assert_success("install over leftovers");
    assert_skill(&fx.home, "alpha", "alpha v1", &run.all());
    assert_eq!(files_under(&fx.data().join("capy/skills")), ["alpha/SKILL.md"]);
    assert!(!fx.data().join("capy/skills/stale").exists());
}

#[test]
fn entries_of_the_user_are_kept_and_reported() {
    let fx = Fixture::new();
    let data = fx.data();
    let checkout = fx.home.join("checkout");
    fs::create_dir_all(&checkout).unwrap();
    let claude = fx.agent_folder(".claude");
    fs::create_dir_all(claude.join("alpha")).unwrap();
    fs::write(claude.join("alpha/keep.txt"), "mine").unwrap();
    fs::write(claude.join("beta"), "mine").unwrap();
    symlink(&checkout, claude.join("gamma")).unwrap();
    let delta = format!("{}/capy/skills/../skills/delta", data.display());
    symlink(&delta, claude.join("delta")).unwrap();
    // The text of this one ends in a line break, which $(…) drops.
    symlink(format!("{}/capy/skills/epsilon\n", data.display()), claude.join("epsilon")).unwrap();
    let names = ["alpha", "beta", "gamma", "delta", "epsilon"];
    let before = snapshot(&claude);
    fx.desktop_release(Some(&[("alpha", "a"), ("beta", "b"), ("gamma", "g"), ("delta", "d"), ("epsilon", "e")]));
    let run = fx.install(&["--skills"]);
    run.assert_success("install --skills with user entries");
    assert_eq!(snapshot(&claude), before, "user entries changed:\n{}", run.all());
    let check = fx.install(&["--check"]).all();
    for name in names {
        has_line(&run.all(), &format!("capy: kept {}: it is not capy's", claude.join(name).display()));
        has_line(&check, &format!("capy: skill {name} in {}: not capy's", claude.display()));
        assert_link(&fx.home, ".agents", name);
    }
}

#[test]
fn unrelated_entries_are_untouched_and_not_mentioned() {
    let fx = Fixture::new();
    let data = fx.data();
    let claude = fx.agent_folder(".claude");
    fs::create_dir_all(claude.join("other")).unwrap();
    fs::write(claude.join("other/keep.txt"), "mine").unwrap();
    symlink(data.join("capy/skills/other"), claude.join("mine")).unwrap();
    let other_before = snapshot(&claude.join("other"));
    let link_before = fs::read_link(claude.join("mine")).unwrap();
    fx.desktop_release(Some(&[("alpha", "a")]));
    let run = fx.install(&["--skills"]);
    run.assert_success("install --skills with unrelated entries");
    assert_eq!(snapshot(&claude.join("other")), other_before, "other folder changed:\n{}", run.all());
    assert_eq!(fs::read_link(claude.join("mine")).unwrap(), link_before, "mine link changed:\n{}", run.all());
    assert!(!mentions_path(&run.all(), &claude.join("other")), "output mentions other:\n{}", run.all());
    assert!(!mentions_path(&run.all(), &claude.join("mine")), "output mentions mine:\n{}", run.all());
    assert_link(&fx.home, ".claude", "alpha");
}

#[test]
fn no_nagging_when_user_entries_cover_all_skills() {
    let fx = Fixture::new();
    for agent in [".agents", ".claude"] {
        let folder = fx.agent_folder(agent);
        fs::create_dir_all(folder.join("alpha")).unwrap();
        fs::write(folder.join("alpha/keep.txt"), "mine").unwrap();
    }
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    let run = fx.install(&[]);
    run.assert_success("plain install with user entries");
    assert!(!run.all().contains("--skills"), "unexpected --skills hint:\n{}", run.all());
}

#[test]
fn check_reports_each_state_without_changing_anything() {
    let fx = Fixture::new();
    let code = fx.install(&["--check"]).status.code();
    let data = fx.data();
    for name in ["alpha", "beta"] {
        fs::create_dir_all(data.join("capy/skills").join(name)).unwrap();
        fs::write(data.join("capy/skills").join(name).join("SKILL.md"), name).unwrap();
    }
    let agents = fx.agent_folder(".agents");
    fs::create_dir_all(&agents).unwrap();
    symlink(data.join("capy/skills/alpha"), agents.join("alpha")).unwrap();
    fs::create_dir_all(agents.join("beta")).unwrap();
    let claude = fx.agent_folder(".claude");
    fs::create_dir_all(&claude).unwrap();
    symlink(data.join("capy/skills/gone"), claude.join("gone")).unwrap();
    let before = snapshot(&fx.home);
    let run = fx.install(&["--check"]);
    let out = run.all();
    has_line(&out, &format!("capy: skill alpha in {}: linked", agents.display()));
    has_line(&out, &format!("capy: skill alpha in {}: not linked", claude.display()));
    has_line(&out, &format!("capy: skill beta in {}: not capy's", agents.display()));
    has_line(&out, &format!("capy: skill gone in {}: broken link", claude.display()));
    assert_eq!(run.status.code(), code, "the skills changed the exit code:\n{out}");
    assert_eq!(snapshot(&fx.home), before, "--check changed HOME:\n{}", out);
    assert!(!fx.tmp().join("gh.log").exists(), "--check ran gh:\n{}", out);
    assert!(!fx.tmp().join("curl.log").exists(), "--check ran curl:\n{}", out);
}

#[test]
fn check_with_nothing_installed_says_so() {
    let fx = Fixture::new();
    let run = fx.install(&["--check"]);
    has_line(&run.all(), "capy: no skills installed");
}

#[test]
fn check_with_missing_dependency_still_prints_skill_lines() {
    let fx = Fixture::new();
    let skill = fx.data().join("capy/skills/alpha");
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "alpha").unwrap();
    link_all_except(&fx.bin(), &["tar"]);
    let run = fx.install_with_path(&["--check"], &fx.bin().display().to_string());
    let out = run.all();
    assert_eq!(run.status.code(), Some(1), "expected exit 1 without tar:\n{out}");
    assert!(out.contains("tar"), "output does not name tar:\n{out}");
    has_line(&out, &format!("capy: skill alpha in {}: not linked", fx.agent_folder(".agents").display()));
    has_line(&out, &format!("capy: skill alpha in {}: not linked", fx.agent_folder(".claude").display()));
}

#[test]
fn conflicting_options_fail_without_installing() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    for args in [
        ["--check", "--skills"],
        ["--skills", "--web"],
        ["--web", "--check"],
        ["--skills", "--skills"],
    ] {
        let run = fx.install(&args);
        assert!(!run.status.success(), "options {:?} unexpectedly succeeded:\n{}", args, run.all());
        assert!(!fx.home.join(".local/share").exists(), "options {:?} created data:\n{}", args, run.all());
        assert!(!fx.home.join(".local/bin").exists(), "options {:?} created bin:\n{}", args, run.all());
        assert!(!fx.tmp().join("gh.log").exists(), "options {:?} ran gh:\n{}", args, run.all());
    }
}

#[test]
fn web_does_not_install_skills() {
    let fx = Fixture::new();
    fx.web_release();
    let run = fx.install(&["--web"]);
    run.assert_success("install --web");
    assert!(!fx.data().join("capy/skills").exists(), "--web installed skills");
    assert!(!fx.home.join(".agents").exists(), "--web created .agents");
    assert!(!fx.home.join(".claude").exists(), "--web created .claude");
    assert!(!run.all().contains("--skills"), "--web printed a skills hint:\n{}", run.all());
}

#[test]
fn home_with_spaces_links_and_checks() {
    let fx = Fixture::with_home("my home");
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    fx.install(&["--skills"]).assert_success("install --skills with a home containing spaces");
    assert_link(&fx.home, ".agents", "alpha");
    assert_link(&fx.home, ".claude", "alpha");
    let run = fx.install(&["--check"]);
    let out = run.all();
    has_line(&out, &format!("capy: skill alpha in {}: linked", fx.agent_folder(".agents").display()));
    has_line(&out, &format!("capy: skill alpha in {}: linked", fx.agent_folder(".claude").display()));
}

#[test]
fn package_skills_filters_files_and_keeps_executable() {
    let dir = TempDir::new("package-skills-filter");
    let tree = dir.path().join("tree");
    let script = tree.join(".github/scripts/package-skills.sh");
    let source = repo().join(".github/scripts/package-skills.sh");
    assert!(source.is_file(), "missing script: {}", source.display());
    fs::create_dir_all(script.parent().unwrap()).unwrap();
    fs::copy(&source, &script).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let good = tree.join("skills/good");
    fs::create_dir_all(good.join("scripts/__pycache__")).unwrap();
    fs::write(good.join("SKILL.md"), "---\nname: good\n---\n").unwrap();
    write_exec(&good.join("scripts/run.sh"), "#!/bin/sh\necho hi\n");
    fs::write(good.join("scripts/__pycache__/x.pyc"), "x").unwrap();
    fs::write(good.join("loose.pyc"), "x").unwrap();
    fs::create_dir_all(tree.join("skills/nope")).unwrap();
    fs::write(tree.join("skills/nope/readme.txt"), "no").unwrap();
    let dest = dir.path().join("dest");
    let run = run_script(&script, &[dest.to_str().unwrap()], dir.path(), None);
    run.assert_success("package-skills.sh");
    let mut top: Vec<String> = fs::read_dir(&dest).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    top.sort();
    assert_eq!(top, ["good"], "unexpected destination entries {:?}:\n{}", top, run.all());
    let files = files_under(&dest);
    assert_eq!(files, ["good/SKILL.md", "good/scripts/run.sh"], "unexpected destination files:\n{}", run.all());
    assert_eq!(fs::read_to_string(dest.join("good/SKILL.md")).unwrap(), "---\nname: good\n---\n");
    let mode = fs::metadata(dest.join("good/scripts/run.sh")).unwrap().permissions().mode();
    assert!(mode & 0o111 != 0, "run.sh is not executable (mode {:o})", mode);
}

#[test]
fn package_skills_matches_repository_skills() {
    let source = repo().join(".github/scripts/package-skills.sh");
    assert!(source.is_file(), "missing script: {}", source.display());
    let dir = TempDir::new("package-skills-repo");
    fs::create_dir_all(dir.path().join("home")).unwrap();
    let dest = dir.path().join("dest");
    let run = run_script(&source, &[dest.to_str().unwrap()], dir.path(), None);
    run.assert_success("package-skills.sh on the repository");
    let mut expected = Vec::new();
    for entry in fs::read_dir(repo().join("skills")).unwrap() {
        let entry = entry.unwrap();
        if entry.path().join("SKILL.md").is_file() {
            expected.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    expected.sort();
    let mut actual = Vec::new();
    for entry in fs::read_dir(&dest).unwrap() {
        let entry = entry.unwrap();
        assert!(entry.path().is_dir(), "unexpected non-folder in destination: {}", entry.path().display());
        actual.push(entry.file_name().to_string_lossy().into_owned());
    }
    actual.sort();
    assert_eq!(actual, expected, "destination folders differ from skills/*/SKILL.md:\n{}", run.all());
    let skills = repo().join("skills");
    let wanted: Vec<_> = files_under(&skills).into_iter().filter(|f| !f.contains("__pycache__") && !f.ends_with(".pyc")).filter(|f| expected.iter().any(|e| f.starts_with(&format!("{e}/")))).collect();
    assert_eq!(files_under(&dest), wanted, "files differ from the repository");
    for file in &wanted {
        assert!(fs::read(dest.join(file)).unwrap() == fs::read(skills.join(file)).unwrap(), "{file} differs from the repository");
    }
    for folder in &actual {
        let text = fs::read_to_string(dest.join(folder).join("SKILL.md")).unwrap();
        let front_matter: Vec<&str> = text.lines().skip_while(|l| l.trim() != "---").skip(1).take_while(|l| l.trim() != "---").collect();
        assert!(front_matter.iter().any(|l| l.trim() == format!("name: {folder}")), "{} lacks `name: {folder}` in front matter:\n{}", folder, text);
    }
}

#[test]
fn package_skills_requires_a_destination() {
    let source = repo().join(".github/scripts/package-skills.sh");
    assert!(source.is_file(), "missing script: {}", source.display());
    let dir = TempDir::new("package-skills-args");
    let work = dir.path().join("work");
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(dir.path().join("home")).unwrap();
    let before = snapshot(dir.path());
    let run = run_script(&source, &[], dir.path(), Some(&work));
    assert!(!run.status.success(), "package-skills.sh without arguments succeeded:\n{}", run.all());
    assert_eq!(snapshot(dir.path()), before, "package-skills.sh without arguments created files:\n{}", run.all());
}

/// The data folder of the user can be anywhere, and both scripts must agree on whose a link is.
#[test]
fn another_data_folder_is_linked_checked_and_uninstalled() {
    let fx = Fixture::new();
    fx.desktop_release(Some(&[("alpha", "alpha v1")]));
    let data = fx.home.join("other data");
    let run = |script: &str, args: &[&str], data: &Path| {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg(repo().join(script)).args(args).current_dir(fx.tmp()).env_clear().env("HOME", &fx.home).env("TMPDIR", fx.tmp()).env("XDG_RUNTIME_DIR", fx.tmp().join("run"));
        run_process(cmd.env("XDG_DATA_HOME", data).env("PATH", format!("{}:/usr/bin:/bin", fx.bin().display())))
    };
    let relative = run("install.sh", &["--skills"], Path::new("relative"));
    assert!(!relative.status.success() && !fx.tmp().join("gh.log").exists(), "links with a relative target:\n{}", relative.all());
    run("install.sh", &["--skills"], &data).assert_success("install --skills");
    let link = fx.agent_folder(".claude").join("alpha");
    assert_eq!(fs::read_link(&link).unwrap(), data.join("capy/skills/alpha"));
    has_line(&run("install.sh", &["--check"], &data).all(), &format!("capy: skill alpha in {}: linked", fx.agent_folder(".claude").display()));
    // Seen from the usual folder, that link is somebody else's.
    run("uninstall.sh", &[], &fx.data()).assert_success("uninstall from the usual folder");
    assert!(fs::symlink_metadata(&link).is_ok());
    run("uninstall.sh", &[], &data).assert_success("uninstall");
    assert!(fs::symlink_metadata(&link).is_err());
}
