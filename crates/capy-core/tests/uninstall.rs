//! `uninstall.sh` in a home of its own, with a `pgrep` that sees no capy running.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(home: &Path, args: &[&str]) -> std::process::Output {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../uninstall.sh");
    Command::new("sh").arg(script).args(args).env_clear().env("HOME", home).env("TMPDIR", home).env("XDG_RUNTIME_DIR", home.join("run"))
        .env("PATH", format!("{}:/usr/bin:/bin", home.join("bin").display())).output().unwrap()
}

fn uninstall(home: &Path, args: &[&str]) -> String {
    let out = run(home, args);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_memory_of_the_spaces_only_goes_away_with_purge() {
    let home = std::env::temp_dir().join(format!("capy-uninstall-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    // Where it really is, seen from this home.
    let root = capy_core::space_memory::root();
    let memory = home.join(".local/state/capy").join(root.strip_prefix(capy_core::state::state_dir()).unwrap()).join("w1/instructions.md");
    for file in [&memory, &home.join(".local/share/capy/uninstall.sh"), &home.join("bin/pgrep"), &home.join("bin/pkill")] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    uninstall(&home, &[]);
    assert!(memory.exists() && !home.join(".local/share/capy").exists());
    // Only told: a real purge also removes a folder that every capy of this user shares.
    let told = uninstall(&home, &["--purge", "--dry-run"]);
    assert!(memory.exists() && told.contains(&format!("would remove {}", home.join(".local/state/capy").display())), "{told}");
    let _ = fs::remove_dir_all(&home);
}

fn fake_home(tag: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("capy-uninstall-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    for file in [&home.join(".local/share/capy/uninstall.sh"), &home.join("bin/pgrep"), &home.join("bin/pkill")] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let skill = home.join(".local/share/capy/skills/alpha");
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "alpha").unwrap();
    home
}

fn agent_folders(home: &Path) -> [PathBuf; 2] {
    [home.join(".agents/skills"), home.join(".claude/skills")]
}

fn setup_agent_entries(home: &Path) {
    let data = home.join(".local/share");
    for folder in agent_folders(home) {
        fs::create_dir_all(folder.join("userdir")).unwrap();
        fs::write(folder.join("userdir/keep.txt"), "mine").unwrap();
        fs::write(folder.join("userfile"), "mine").unwrap();
        symlink(data.join("capy/skills/alpha"), folder.join("alpha")).unwrap();
        symlink(data.join("capy/skills/gone"), folder.join("gone")).unwrap();
        symlink(data.join("capy/skills-old/a"), folder.join("a")).unwrap();
        symlink(data.join("capy/skills/../../b"), folder.join("b")).unwrap();
        symlink(data.join("capy/skills/other"), folder.join("c")).unwrap();
        // The text of this one ends in a line break, which $(…) drops.
        symlink(format!("{}/capy/skills/d\n", data.display()), folder.join("d")).unwrap();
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

#[test]
fn removes_only_links_that_are_capys() {
    let home = fake_home("only-capys");
    setup_agent_entries(&home);
    let folders = agent_folders(&home);
    let before: Vec<_> = folders.iter().map(|f| snapshot(f)).collect();
    let expected: Vec<_> = before.iter().map(|snap| snap.iter().filter(|(p, _)| p != "alpha" && p != "gone").cloned().collect::<Vec<_>>()).collect();
    let out = uninstall(&home, &[]);
    for folder in &folders {
        assert!(folder.is_dir(), "agent folder disappeared: {}", folder.display());
        for name in ["alpha", "gone"] {
            let path = folder.join(name);
            has_line(&out, &format!("capy: removed {}", path.display()));
            assert!(fs::symlink_metadata(&path).is_err(), "link was not removed: {}\n{}", path.display(), out);
        }
        for name in ["a", "b", "c", "d", "userdir", "userfile"] {
            let path = folder.join(name);
            assert!(!mentions_path(&out, &path), "output mentions untouched {}:\n{}", path.display(), out);
        }
    }
    let after: Vec<_> = folders.iter().map(|f| snapshot(f)).collect();
    assert_eq!(after, expected, "agent folders changed beyond alpha/gone:\n{out}");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn dry_run_only_tells_capys_links() {
    let home = fake_home("dry-run");
    setup_agent_entries(&home);
    let folders = agent_folders(&home);
    let before = snapshot(&home);
    let out = uninstall(&home, &["--dry-run"]);
    assert_eq!(snapshot(&home), before, "--dry-run changed HOME:\n{out}");
    for folder in &folders {
        for name in ["alpha", "gone"] {
            has_line(&out, &format!("capy: would remove {}", folder.join(name).display()));
        }
        for name in ["a", "b", "c", "d", "userdir", "userfile"] {
            assert!(!mentions_path(&out, &folder.join(name)), "output mentions untouched {}:\n{}", folder.join(name).display(), out);
        }
    }
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn purge_dry_run_only_tells_capys_links() {
    let home = fake_home("purge-dry-run");
    setup_agent_entries(&home);
    let folders = agent_folders(&home);
    let before_agents: Vec<_> = folders.iter().map(|f| snapshot(f)).collect();
    let before_home = snapshot(&home);
    let out = uninstall(&home, &["--purge", "--dry-run"]);
    for folder in &folders {
        for name in ["alpha", "gone"] {
            has_line(&out, &format!("capy: would remove {}", folder.join(name).display()));
        }
        for name in ["a", "b", "c", "d", "userdir", "userfile"] {
            assert!(!mentions_path(&out, &folder.join(name)), "output mentions untouched {}:\n{}", folder.join(name).display(), out);
        }
    }
    let after_agents: Vec<_> = folders.iter().map(|f| snapshot(f)).collect();
    assert_eq!(after_agents, before_agents, "--purge --dry-run changed agent folders:\n{out}");
    assert_eq!(snapshot(&home), before_home, "--purge --dry-run changed HOME:\n{out}");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn second_uninstall_removes_a_broken_capy_link_created_between() {
    let home = fake_home("second-run");
    let folders = agent_folders(&home);
    for folder in &folders {
        fs::create_dir_all(folder).unwrap();
    }
    uninstall(&home, &[]);
    let data = home.join(".local/share");
    for folder in &folders {
        symlink(data.join("capy/skills/late"), folder.join("late")).unwrap();
    }
    let out = uninstall(&home, &[]);
    for folder in &folders {
        let path = folder.join("late");
        has_line(&out, &format!("capy: removed {}", path.display()));
        assert!(fs::symlink_metadata(&path).is_err(), "broken capy link survived: {}\n{}", path.display(), out);
        assert!(folder.is_dir(), "agent folder disappeared: {}", folder.display());
    }
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn what_cannot_be_removed_is_told_and_does_not_stop_the_rest() {
    let home = fake_home("read-only");
    setup_agent_entries(&home);
    let [locked, open] = agent_folders(&home);
    let skill = home.join(".local/share/capy/skills/alpha");
    let cache = home.join(".cache/capy/remote-bin");
    fs::create_dir_all(&cache).unwrap();
    let mode = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    mode(&locked, 0o555);
    mode(&skill, 0o555);
    // Root writes anywhere: there is nothing to check then.
    if fs::write(locked.join("probe"), "").is_err() {
        let out = run(&home, &[]);
        let told = String::from_utf8(out.stdout).unwrap();
        assert!(!out.status.success(), "{told}");
        has_line(&told, &format!("capy: could not remove {}", locked.join("alpha").display()));
        has_line(&told, &format!("capy: could not remove {}", home.join(".local/share/capy").display()));
        has_line(&told, &format!("capy: removed {}", open.join("alpha").display()));
        assert!(fs::symlink_metadata(locked.join("alpha")).is_ok());
        assert!(!cache.exists(), "the rest stayed:\n{told}");
    }
    mode(&locked, 0o755);
    mode(&skill, 0o755);
    let _ = fs::remove_dir_all(&home);
}
