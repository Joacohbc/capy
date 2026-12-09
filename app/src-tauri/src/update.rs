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

/// Replaces the installed UI bundle the way install.sh does: copied beside it, then swapped in.
fn swap_dist(from: &Path, to: &Path) -> Result<(), String> {
    let staged = to.with_file_name(".dist.new");
    let _ = std::fs::remove_dir_all(&staged);
    copy_dir(from, &staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    let _ = std::fs::remove_dir_all(to);
    std::fs::rename(&staged, to).map_err(|e| format!("{}: {e}", to.display()))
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

fn install() -> Result<Installed, String> {
    if !ENABLED {
        return Err("this build does not update itself (built locally)".into());
    }
    let dir = exe()?.parent().map(Path::to_path_buf).ok_or("cannot locate the install folder")?;
    let probe = dir.join(".capy-write-test");
    std::fs::write(&probe, b"").map_err(|_| format!("{} is not writable: update with install.sh", dir.display()))?;
    let _ = std::fs::remove_file(&probe);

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
        if src.join("dist/index.html").is_file() {
            swap_dist(&src.join("dist"), &data_dir().join("capy/dist"))?;
        }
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
    fn the_ui_bundle_is_swapped_whole() {
        let root = std::env::temp_dir().join(format!("capy-update-dist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("new/assets")).unwrap();
        std::fs::write(root.join("new/index.html"), "new").unwrap();
        std::fs::write(root.join("new/assets/a.js"), "a").unwrap();
        std::fs::create_dir_all(root.join("share/dist")).unwrap();
        std::fs::write(root.join("share/dist/old.js"), "old").unwrap();
        swap_dist(&root.join("new"), &root.join("share/dist")).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("share/dist/index.html")).unwrap(), "new");
        assert!(root.join("share/dist/assets/a.js").is_file());
        assert!(!root.join("share/dist/old.js").exists(), "nothing of the old bundle stays");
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
