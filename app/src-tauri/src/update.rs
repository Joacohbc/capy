//! Self-update from the GitHub releases (.docs/releases.md). Only release builds made by CI
//! (`CAPY_RELEASE` set at compile time) update themselves; a local `cargo build` never replaces
//! its own binary. Downloads go through `curl`, the archive is checked with `sha256sum` and the
//! binaries are replaced by rename, so the running capy and capyd keep their old files until they
//! restart.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const REPO: &str = "Joacohbc/capy";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const ENABLED: bool = match option_env!("CAPY_RELEASE") {
    Some(v) => !v.is_empty(),
    None => false,
};

/// Path of the capy binary as launched; after an update `/proc/self/exe` points at the replaced
/// (deleted) file, so restarts use this one.
static LAUNCHED_AS: OnceLock<PathBuf> = OnceLock::new();

pub fn remember_exe() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = LAUNCHED_AS.set(exe);
    }
}

fn exe() -> Result<PathBuf, String> {
    LAUNCHED_AS.get().cloned().ok_or_else(|| "cannot locate the capy binary".into())
}

#[derive(Serialize)]
pub struct UpdateInfo {
    enabled: bool,
    current: String,
    latest: Option<String>,
    available: bool,
    notes: String,
    url: String,
}

#[derive(Serialize)]
pub struct Installed {
    version: String,
    /// The new capyd speaks another protocol: the running daemon must stop (closing terminals).
    protocol_changed: bool,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// "v1.2.3" / "1.2.3" → (1, 2, 3).
fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.trim_start_matches('v').split('.').map(|p| p.parse::<u64>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse_version(latest), parse_version(current)), (Some(l), Some(c)) if l > c)
}

fn run(cmd: &mut Command, what: &str) -> Result<Vec<u8>, String> {
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| format!("{what}: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{what}: {}", err.trim()));
    }
    Ok(out.stdout)
}

fn curl(url: &str, dest: Option<&Path>) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsSL", "--max-time", "300", "-H", "Accept: application/vnd.github+json", "-A", "capy-updater", url]);
    if let Some(dest) = dest {
        cmd.arg("-o").arg(dest);
    }
    run(&mut cmd, "curl")
}

fn latest_release() -> Result<Release, String> {
    let body = curl(&format!("https://api.github.com/repos/{REPO}/releases/latest"), None)?;
    serde_json::from_slice(&body).map_err(|e| format!("release: {e}"))
}

fn check() -> Result<UpdateInfo, String> {
    let mut info = UpdateInfo { enabled: ENABLED, current: CURRENT.into(), latest: None, available: false, notes: String::new(), url: String::new() };
    if !ENABLED {
        return Ok(info);
    }
    let release = latest_release()?;
    info.available = is_newer(&release.tag_name, CURRENT);
    info.latest = Some(release.tag_name.trim_start_matches('v').into());
    info.notes = release.body.unwrap_or_default();
    info.url = release.html_url;
    Ok(info)
}

/// Copies `from` next to `to` and renames it over `to`, so a running process keeps the old file.
fn replace(from: &Path, to: &Path) -> Result<(), String> {
    let staged = to.with_file_name(format!(".{}.new", to.file_name().and_then(|n| n.to_str()).unwrap_or("bin")));
    std::fs::copy(from, &staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    std::fs::rename(&staged, to).map_err(|e| format!("{}: {e}", to.display()))
}

/// The desktop archive of `version`: the release also carries capy-web and capyd tarballs whose
/// names end the same way, so only the exact name will do.
fn desktop_archive(version: &str) -> String {
    format!("capy-{version}-linux-x86_64.tar.gz")
}

fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"))
}

/// Replaces the UI bundle and the user skills in `data` with those of the extracted archive `src`;
/// one that the archive lacks stays as it is. Agents see the skills through links to this folder,
/// so the links stay as they are ([`relink`] changes those of a skill with a new name).
fn swap_data(src: &Path, data: &Path) -> Result<(), String> {
    for (name, sample) in [("dist", "dist/index.html"), ("skills", "skills")] {
        if src.join(sample).exists() {
            swap_folder(&src.join(name), &data.join("capy"), name)?;
        }
    }
    Ok(())
}

/// When capy opens: the version that downloads an update is the previous one, and does not know the
/// new names.
pub fn relink_skills() {
    let (home, data) = (PathBuf::from(std::env::var_os("HOME").unwrap_or_default()), data_dir());
    // A relative path would start at the current folder.
    if home.is_absolute() && data.is_absolute() {
        relink(&home, &data);
    }
}

/// Skills that changed their name.
const RENAMED: [(&str, &str); 1] = [("capy-delegate", "capy-move-to-machine")];

/// Where capy's link to the old name of a skill was, puts one to the new name, as install.sh does.
/// Whatever is not that exact link belongs to the user. A failure leaves the old link: only the
/// agents would notice, and `install.sh --skills` corrects it.
fn relink(home: &Path, data: &Path) {
    let skills = data.join("capy/skills");
    for (old, new) in RENAMED {
        if skills.join(old).exists() || !skills.join(new).is_dir() {
            continue;
        }
        for agent in [".agents/skills", ".claude/skills"] {
            let (from, to) = (home.join(agent).join(old), home.join(agent).join(new));
            // The exact text, as install.sh compares it: for `Path`, `a/b/` is the same as `a/b`.
            let mut ours = data.as_os_str().to_owned();
            ours.push(format!("/capy/skills/{old}"));
            if !std::fs::read_link(&from).is_ok_and(|target| target.as_os_str() == ours) {
                continue;
            }
            if std::fs::symlink_metadata(&to).is_ok() || std::os::unix::fs::symlink(skills.join(new), &to).is_ok() {
                let _ = std::fs::remove_file(&from);
            }
        }
    }
}

/// Replaces a folder whole, the way install.sh does: copied beside it, then swapped in. The old one
/// is moved aside first, so a file in it that cannot be deleted does not stop the update halfway;
/// what earlier updates could not delete is tried again.
fn swap_folder(from: &Path, data: &Path, name: &str) -> Result<(), String> {
    let to = data.join(name);
    let staged = data.join(format!(".{name}.new"));
    let old_prefix = format!(".{name}.old.");
    let _ = std::fs::remove_dir_all(&staged);
    copy_dir(from, &staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    if std::fs::symlink_metadata(&to).is_ok() {
        // A name of its own: this process may have left one that cannot be deleted.
        let old = (0u32..).map(|n| data.join(format!("{old_prefix}{}-{n}", std::process::id()))).find(|p| std::fs::symlink_metadata(p).is_err());
        std::fs::rename(&to, old.unwrap_or_else(|| data.join(&old_prefix))).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    std::fs::rename(&staged, &to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(data).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&old_prefix) {
            // Without following it when it is a link.
            let _ = std::fs::remove_dir_all(entry.path()).or_else(|_| std::fs::remove_file(entry.path()));
        }
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn probe_writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(".capy-write-test");
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&probe, b""))
        .map_err(|_| format!("{} is not writable: update with install.sh", dir.display()))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

fn install() -> Result<Installed, String> {
    if !ENABLED {
        return Err("this build does not update itself (built locally)".into());
    }
    let dir = exe()?.parent().map(Path::to_path_buf).ok_or("cannot locate the install folder")?;
    // Both before downloading: a failure after the first replaced file leaves two versions mixed.
    probe_writable(&dir)?;
    probe_writable(&data_dir().join("capy"))?;

    let release = latest_release()?;
    let version = release.tag_name.trim_start_matches('v').to_string();
    let wanted = desktop_archive(&version);
    let archive = release.assets.iter().find(|a| a.name == wanted).ok_or("the release has no linux-x86_64 build")?;
    let checksum = release.assets.iter().find(|a| a.name == format!("{}.sha256", archive.name)).ok_or("the release has no checksum")?;

    let tmp = std::env::temp_dir().join(format!("capy-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = (|| {
        curl(&archive.browser_download_url, Some(&tmp.join(&archive.name)))?;
        curl(&checksum.browser_download_url, Some(&tmp.join(&checksum.name)))?;
        run(Command::new("sha256sum").arg("-c").arg(&checksum.name).current_dir(&tmp), "checksum")?;
        run(Command::new("tar").arg("-xzf").arg(&archive.name).current_dir(&tmp), "tar")?;
        let src = tmp.join(archive.name.trim_end_matches(".tar.gz"));
        // Releases before the flag existed answer nothing: assume the same protocol rather than
        // closing every terminal on a guess.
        let protocol = run(Command::new(src.join("capyd")).arg("--protocol-version"), "capyd")
            .ok()
            .and_then(|out| String::from_utf8_lossy(&out).trim().parse::<u32>().ok());
        replace(&src.join("capyd"), &dir.join("capyd"))?;
        // capy-web and its UI bundle ship with the desktop since they are started from it; older
        // releases lack them.
        if src.join("capy-web").is_file() {
            replace(&src.join("capy-web"), &dir.join("capy-web"))?;
        }
        swap_data(&src, &data_dir())?;
        replace(&src.join("capy"), &dir.join("capy"))?;
        Ok(Installed { version: version.clone(), protocol_changed: matches!(protocol, Some(p) if p != capy_proto::PROTOCOL_VERSION) })
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

#[tauri::command]
pub async fn update_check() -> Result<UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(check).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn update_install() -> Result<Installed, String> {
    tauri::async_runtime::spawn_blocking(install).await.map_err(|e| e.to_string())?
}

/// Starts the (possibly updated) capy binary and closes this one; terminals live in capyd and
/// survive. With `stop_daemon`, capyd is asked to quit first (needed when the protocol changed).
#[tauri::command]
pub fn app_restart(app: tauri::AppHandle, stop_daemon: bool) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    if stop_daemon {
        let _ = Command::new("pkill").args(["-x", "capyd"]).status();
    }
    let mut cmd = Command::new(exe()?);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // SAFETY: setsid only detaches the child from this process group before exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn().map_err(|e| format!("restart: {e}"))?;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_takes_the_desktop_archive_not_capy_web_or_capyd() {
        let names = ["capy-web-0.18.0-linux-x86_64.tar.gz", "capyd-0.18.0-linux-x86_64.tar.gz", "capy-0.18.0-linux-x86_64.tar.gz"];
        assert_eq!(names.iter().find(|n| **n == desktop_archive("0.18.0")), Some(&"capy-0.18.0-linux-x86_64.tar.gz"));
    }

    #[test]
    fn a_skill_with_a_new_name_takes_the_place_of_the_link_of_capy_and_of_nothing_else() {
        let root = std::env::temp_dir().join(format!("capy-relink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (data, [old, new]) = (root.join("share"), ["capy-delegate", "capy-move-to-machine"]);
        let skills = data.join("capy/skills");
        let link = std::os::unix::fs::symlink::<PathBuf, PathBuf>;
        let at = |home: &str, agent: &str, name: &str| root.join(home).join(agent).join("skills").join(name);
        for home in ["a", "b"] {
            for agent in [".agents", ".claude"] {
                std::fs::create_dir_all(root.join(home).join(agent).join("skills")).unwrap();
            }
        }
        std::fs::create_dir_all(skills.join(old)).unwrap();
        link(skills.join(old), at("a", ".claude", old)).unwrap();
        relink(&root.join("a"), &data);
        assert!(at("a", ".claude", old).exists(), "before the update");

        std::fs::rename(skills.join(old), skills.join(new)).unwrap();
        let mine = PathBuf::from(format!("{}/", skills.join(old).display()));
        link(mine.clone(), at("a", ".agents", old)).unwrap();
        relink(&root.join("a"), &data);
        assert_eq!(std::fs::read_link(at("a", ".claude", new)).unwrap(), skills.join(new));
        assert!(std::fs::symlink_metadata(at("a", ".claude", old)).is_err());
        assert_eq!(std::fs::read_link(at("a", ".agents", old)).unwrap().as_os_str(), mine.as_os_str(), "one of the user");
        assert!(std::fs::symlink_metadata(at("a", ".agents", new)).is_err(), "it was not linked there");

        link(skills.join(old), at("b", ".claude", old)).unwrap();
        std::fs::create_dir_all(at("b", ".claude", new)).unwrap();
        relink(&root.join("b"), &data);
        assert!(at("b", ".claude", new).is_dir() && std::fs::read_link(at("b", ".claude", new)).is_err(), "a folder of the user");
        assert!(std::fs::symlink_metadata(at("b", ".claude", old)).is_err(), "capy's link led nowhere");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_ui_bundle_and_the_skills_are_swapped_whole_and_only_if_they_come() {
        let root = std::env::temp_dir().join(format!("capy-update-dist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |path: &str, text: &str| {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), text).unwrap();
        };
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        write("new/dist/index.html", "new");
        write("new/dist/assets/a.js", "a");
        write("share/capy/dist/old.js", "old");
        write("share/capy/skills/alpha/SKILL.md", "old");
        write("share/capy/skills/gone/SKILL.md", "old");
        write("share/capy/uninstall.sh", "kept");
        std::fs::create_dir_all(root.join("agents")).unwrap();
        let link = root.join("agents/alpha");
        std::os::unix::fs::symlink(root.join("share/capy/skills/alpha"), &link).unwrap();

        swap_data(&root.join("new"), &root.join("share")).unwrap();
        assert_eq!(read("share/capy/dist/index.html"), "new");
        assert!(root.join("share/capy/dist/assets/a.js").is_file());
        assert!(!root.join("share/capy/dist/old.js").exists(), "nothing of the old bundle stays");
        assert_eq!(read("share/capy/skills/gone/SKILL.md"), "old", "an archive without skills leaves them");

        write("skills-only/skills/alpha/SKILL.md", "new");
        swap_data(&root.join("skills-only"), &root.join("share")).unwrap();
        assert_eq!(read("share/capy/skills/alpha/SKILL.md"), "new");
        assert!(!root.join("share/capy/skills/gone").exists(), "nothing of the old skills stays");
        assert_eq!(read("share/capy/dist/index.html"), "new", "an archive without dist leaves it");
        assert_eq!(read("share/capy/uninstall.sh"), "kept");
        assert_eq!(std::fs::read_link(&link).unwrap(), root.join("share/capy/skills/alpha"));
        assert_eq!(read("agents/alpha/SKILL.md"), "new", "agents see the new version");
        let left: Vec<_> = std::fs::read_dir(root.join("share/capy")).unwrap().map(|e| e.unwrap().file_name()).filter(|n| n.to_string_lossy().starts_with('.')).collect();
        assert!(left.is_empty(), "{left:?}");

        // A program of a skill, run as root, leaves files that the user cannot delete.
        use std::os::unix::fs::PermissionsExt;
        let locked = root.join("share/capy/skills/alpha");
        let mode = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        mode(&locked, 0o555);
        write("third/skills/alpha/SKILL.md", "third");
        swap_data(&root.join("third"), &root.join("share")).unwrap();
        assert_eq!(read("agents/alpha/SKILL.md"), "third");

        // What an interrupted update left is neither installed nor kept.
        write("share/capy/.skills.new/stale/SKILL.md", "stale");
        write("share/capy/.skills.old.1/alpha/SKILL.md", "stale");
        swap_data(&root.join("third"), &root.join("share")).unwrap();
        assert!(!root.join("share/capy/skills/stale").exists());
        assert!(!root.join("share/capy/.skills.old.1").exists());

        // A copy that fails leaves the installed skills as they were.
        write("broken/skills/alpha/SKILL.md", "broken");
        std::os::unix::fs::symlink("nowhere", root.join("broken/skills/alpha/link")).unwrap();
        assert!(swap_data(&root.join("broken"), &root.join("share")).is_err());
        assert_eq!(read("agents/alpha/SKILL.md"), "third");
        for entry in std::fs::read_dir(root.join("share/capy")).unwrap().flatten() {
            if entry.file_name().to_string_lossy().starts_with(".skills.old.") {
                mode(&entry.path().join("alpha"), 0o755);
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_that_cannot_be_written_is_told_before_updating() {
        let root = std::env::temp_dir().join(format!("capy-update-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(probe_writable(&root.join("share/capy")), Ok(()));
        assert_eq!(std::fs::read_dir(root.join("share/capy")).unwrap().count(), 0);
        std::fs::write(root.join("file"), "").unwrap();
        assert!(probe_writable(&root.join("file")).unwrap_err().contains("install.sh"));
        use std::os::unix::fs::PermissionsExt;
        let locked = root.join("locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Root writes anywhere: there is nothing to check then.
        if std::fs::write(locked.join("x"), "").is_err() {
            assert!(probe_writable(&locked).is_err());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.3.0", "0.2.9"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.1.9", "0.2.0"));
        assert!(!is_newer("nightly", "0.2.0"));
    }
}
