//! App icon chosen in settings (`ui.appIcon`): the window icon, and the desktop icon when capy
//! was installed by install.sh (files under ~/.local/share/icons/hicolor named capy.*).

use std::path::{Path, PathBuf};
use tauri::image::Image;
use tauri::Manager;

struct Variant {
    svg: &'static [u8],
    png: [(&'static str, &'static [u8]); 4],
}

macro_rules! variant {
    ($name:literal) => {
        Variant {
            svg: include_bytes!(concat!("../../../assets/app-icons/", $name, ".svg")),
            png: [
                ("32x32", include_bytes!(concat!("../icons/app/", $name, "/32.png"))),
                ("128x128", include_bytes!(concat!("../icons/app/", $name, "/128.png"))),
                ("256x256", include_bytes!(concat!("../icons/app/", $name, "/256.png"))),
                ("512x512", include_bytes!(concat!("../icons/app/", $name, "/512.png"))),
            ],
        }
    };
}

pub const DEFAULT: &str = "peek";
pub const TESTING: &str = "testing";

pub const IS_RELEASE: bool = match option_env!("CAPY_RELEASE") {
    Some(v) => !v.is_empty(),
    None => false,
};

/// Gives local (non-release) builds a distinct GTK/X11 `WM_CLASS` (`capy-testing`) before GTK maps
/// any window, so desktop environments (Cinnamon's Alt-Tab and panel) do not match `capy.desktop`
/// and instead display the window's testing hard-hat icon.
pub fn configure_process_class() {
    #[cfg(target_os = "linux")]
    if !IS_RELEASE {
        extern "C" {
            fn g_set_prgname(prgname: *const libc::c_char);
        }
        unsafe {
            g_set_prgname(c"capy-testing".as_ptr());
        }
    }
}

fn effective_name(requested: Option<&str>, is_release: bool) -> &str {
    if !is_release {
        return TESTING;
    }
    requested.unwrap_or(DEFAULT)
}

fn variant(name: &str) -> Variant {
    match name {
        "onsen" => variant!("onsen"),
        "yuzu" => variant!("yuzu"),
        "testing" => variant!("testing"),
        _ => variant!("peek"),
    }
}

fn hicolor() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share")))?;
    Some(data.join("icons/hicolor"))
}

/// Rewrites the installed desktop icons when they differ; does nothing if install.sh never put
/// them there (a package or a dev build owns its own icons).
fn update_desktop_icons(v: &Variant) -> Result<bool, String> {
    let Some(root) = hicolor() else { return Ok(false) };
    if !root.join("128x128/apps/capy.png").exists() {
        return Ok(false);
    }
    let mut changed = false;
    let mut write = |path: PathBuf, bytes: &[u8]| -> Result<(), String> {
        if std::fs::read(&path).ok().as_deref() == Some(bytes) {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        changed = true;
        Ok(())
    };
    for (size, bytes) in v.png {
        write(root.join(size).join("apps/capy.png"), bytes)?;
    }
    write(root.join("scalable/apps/capy.svg"), v.svg)?;
    if changed {
        // Desktops read the icon theme through this cache; without it the old icon stays.
        let _ = std::process::Command::new("gtk-update-icon-cache").args(["-f", "-t", "-q"]).arg(&root).status();
    }
    Ok(changed)
}

fn set_window_icons(app: &tauri::AppHandle, v: &Variant) -> Result<(), String> {
    let icon = Image::from_bytes(v.png[2].1).map_err(|e| e.to_string())?;
    for window in app.webview_windows().values() {
        window.set_icon(icon.clone()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Applies the testing hard-hat icon and window title immediately on startup for local builds.
pub fn apply_initial(app: &tauri::AppHandle) -> Result<(), String> {
    if !IS_RELEASE {
        set_window_icons(app, &variant(TESTING))?;
        for window in app.webview_windows().values() {
            let _ = window.set_title("capy (testing)");
        }
    }
    Ok(())
}

#[tauri::command]
pub fn app_icon_apply(app: tauri::AppHandle, name: Option<String>) -> Result<(), String> {
    let v = variant(effective_name(name.as_deref(), IS_RELEASE));
    set_window_icons(&app, &v)?;
    // Local/testing builds must never overwrite the installed desktop launcher icons.
    if IS_RELEASE {
        update_desktop_icons(&v)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_unknown_names_use_peek() {
        let peek: &[u8] = include_bytes!("../../../assets/app-icons/peek.svg");
        assert_eq!(variant(DEFAULT).svg, peek);
        assert_eq!(variant("unknown").svg, peek);
        assert_ne!(variant("onsen").svg, peek);
    }

    #[test]
    fn local_builds_always_use_testing_icon() {
        let testing: &[u8] = include_bytes!("../../../assets/app-icons/testing.svg");
        let peek: &[u8] = include_bytes!("../../../assets/app-icons/peek.svg");
        assert_eq!(effective_name(None, false), TESTING);
        assert_eq!(effective_name(Some("onsen"), false), TESTING);
        assert_eq!(effective_name(Some("onsen"), true), "onsen");
        assert_eq!(effective_name(None, true), DEFAULT);
        assert_eq!(variant(TESTING).svg, testing);
        assert_ne!(variant(TESTING).svg, peek);
    }
}
