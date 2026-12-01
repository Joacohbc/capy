//! Finds the desktop icon of a running program, the way launchers do: match the process name
//! against installed `.desktop` entries (Exec, StartupWMClass, file name), then resolve their
//! `Icon=` through the icon theme directories. Only SVG and PNG files are returned.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

const SIZES: [&str; 8] = ["scalable", "48x48", "64x64", "128x128", "32x32", "256x256", "24x24", "512x512"];
const MAX_CACHE: usize = 512;

#[derive(Default)]
pub struct AppIcons {
    /// Lower-cased program key → icon name or absolute path, built on first use.
    index: Option<HashMap<String, String>>,
    resolved: HashMap<String, Option<PathBuf>>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![home().join(".local/share")];
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(system.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    dirs.extend([
        home().join(".local/share/flatpak/exports/share"),
        PathBuf::from("/var/lib/flatpak/exports/share"),
        PathBuf::from("/var/lib/snapd/desktop"),
    ]);
    dirs.dedup();
    dirs
}

/// Parses the `[Desktop Entry]` group into (keys that identify the program, icon).
pub fn parse_desktop(stem: &str, text: &str) -> Option<(Vec<String>, String)> {
    let mut in_entry = false;
    let (mut icon, mut exec, mut wm_class) = (None, None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(v) = line.strip_prefix("Icon=") {
            icon = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Exec=") {
            exec = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("StartupWMClass=") {
            wm_class = Some(v.trim().to_string());
        }
    }
    let icon = icon.filter(|i| !i.is_empty())?;
    let mut keys = vec![stem.to_lowercase()];
    if let Some(last) = stem.rsplit('.').next() {
        keys.push(last.to_lowercase());
    }
    if let Some(exec) = exec {
        let program = exec.split_whitespace().find(|t| !t.contains('=') && *t != "env").unwrap_or("");
        let base = program.rsplit('/').next().unwrap_or(program).trim_matches('"');
        if !base.is_empty() && base != "flatpak" && base != "snap" {
            keys.push(base.to_lowercase());
        }
    }
    if let Some(wm) = wm_class {
        keys.push(wm.to_lowercase());
    }
    Some((keys, icon))
}

fn build_index() -> HashMap<String, String> {
    let mut index = HashMap::new();
    for dir in data_dirs() {
        let Ok(entries) = std::fs::read_dir(dir.join("applications")) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Some((keys, icon)) = parse_desktop(stem, &text) else { continue };
            for key in keys {
                index.entry(key).or_insert_with(|| icon.clone());
            }
        }
    }
    index
}

fn theme_roots() -> Vec<PathBuf> {
    let mut roots = vec![home().join(".local/share/icons"), home().join(".icons")];
    roots.extend(data_dirs().into_iter().map(|d| d.join("icons")));
    roots
}

/// Resolves an icon name in hicolor first, then any other installed theme, then pixmaps.
pub fn resolve_icon(name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);
    if direct.is_absolute() {
        return is_image(direct).then(|| direct.to_path_buf());
    }
    for root in theme_roots() {
        let mut themes = vec![root.join("hicolor")];
        if let Ok(entries) = std::fs::read_dir(&root) {
            let mut others: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.ends_with("hicolor")).collect();
            others.sort();
            themes.extend(others);
        }
        for theme in themes {
            for size in SIZES {
                for ext in ["svg", "png"] {
                    let file = theme.join(size).join("apps").join(format!("{name}.{ext}"));
                    if file.is_file() {
                        return Some(file);
                    }
                }
            }
        }
    }
    for dir in data_dirs() {
        for ext in ["svg", "png"] {
            let file = dir.join("pixmaps").join(format!("{name}.{ext}"));
            if file.is_file() {
                return Some(file);
            }
        }
    }
    None
}

fn is_image(path: &Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()), Some("svg" | "png")) && path.is_file()
}

impl AppIcons {
    /// Icon file for a process name (`comm`, at most 15 chars), trying common launcher name
    /// variants (`vivaldi-bin` → `vivaldi`) and then the display label; cached.
    pub fn lookup(&mut self, program: &str, label: &str) -> Option<PathBuf> {
        let cache_key = format!("{}\u{0}{}", program.to_lowercase(), label.to_lowercase());
        if let Some(found) = self.resolved.get(&cache_key) {
            return found.clone();
        }
        let index = self.index.get_or_insert_with(build_index);
        let found = candidates(program, label).into_iter().find_map(|key| {
            let named = index
                .get(&key)
                .cloned()
                .or_else(|| (key.len() >= 15).then(|| index.iter().find(|(k, _)| k.starts_with(&key)).map(|(_, v)| v.clone())).flatten());
            named.as_deref().and_then(resolve_icon).or_else(|| resolve_icon(&key))
        });
        if self.resolved.len() >= MAX_CACHE {
            self.resolved.clear();
        }
        self.resolved.insert(cache_key, found.clone());
        found
    }
}

const SUFFIXES: [&str; 7] = ["-bin", ".bin", "_bin", "-stable", "-browser", "-wrapped", "-real"];

/// Names to try for a program, most specific first.
pub fn candidates(program: &str, label: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: &str| {
        let s = s.trim().to_lowercase();
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    push(program);
    let lower = program.to_lowercase();
    for suffix in SUFFIXES {
        if let Some(stripped) = lower.strip_suffix(suffix) {
            push(stripped);
        }
    }
    if let Some((head, _)) = lower.split_once(['-', '.', '_']) {
        if head.len() >= 3 {
            push(head);
        }
    }
    push(label);
    push(&label.replace(' ', "-"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entries_map_programs_to_icons() {
        let text = "[Desktop Entry]\nName=CopyQ\nExec=env QT_X=1 /usr/bin/copyq --start-server show\nIcon=copyq\nStartupWMClass=CopyQ-Main\n[Desktop Action New]\nIcon=other\n";
        let (keys, icon) = parse_desktop("com.github.hluk.copyq", text).unwrap();
        assert_eq!(icon, "copyq");
        assert!(keys.contains(&"copyq".to_string()));
        assert!(keys.contains(&"copyq-main".to_string()));
        assert!(parse_desktop("x", "[Desktop Entry]\nName=x\n").is_none());
        assert_eq!(candidates("vivaldi-bin", "Vivaldi"), vec!["vivaldi-bin", "vivaldi"]);
        assert_eq!(candidates("claude", "Claude Code"), vec!["claude", "claude code", "claude-code"]);
    }
}
