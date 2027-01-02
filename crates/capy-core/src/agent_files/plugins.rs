//! Finds the enabled plugins of an agent and where each one is installed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{one_line, read_regular, same_dir};

const MAX_JSON_BYTES: u64 = 1024 * 1024;
const MAX_PLUGINS: usize = 200;

pub(super) struct PluginEntry {
    pub name: String,
    pub install_path: PathBuf,
}

pub(super) fn enabled_plugins(home: &Path, root: &Path, list: &str) -> Vec<PluginEntry> {
    let Some(Value::Object(document)) = read_json(&home.join(list)) else {
        return Vec::new();
    };
    let Some(Value::Object(plugins)) = document.get("plugins") else {
        return Vec::new();
    };
    let enabled = enabled_overlays(home, root, list);
    let mut keys: Vec<&String> = plugins.keys().collect();
    keys.sort();
    let mut out = Vec::new();
    for key in keys {
        if out.len() >= MAX_PLUGINS {
            break;
        }
        if enabled.get(key) == Some(&false) {
            continue;
        }
        let Some(Value::Array(entries)) = plugins.get(key) else { continue; };
        let Some(install_path) = applicable_install_path(entries, root) else { continue; };
        out.push(PluginEntry { name: one_line(key), install_path });
    }
    out
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = read_regular(path, MAX_JSON_BYTES)?;
    serde_json::from_slice(&bytes).ok()
}

fn enabled_overlays(home: &Path, root: &Path, list: &str) -> HashMap<String, bool> {
    let config = Path::new(list).parent().and_then(Path::parent).unwrap_or(Path::new(""));
    let files = [
        home.join(config).join("settings.json"),
        root.join(config).join("settings.json"),
        root.join(config).join("settings.local.json"),
    ];
    let mut enabled = HashMap::new();
    for path in files {
        apply_settings(&path, &mut enabled);
    }
    enabled
}

fn apply_settings(path: &Path, enabled: &mut HashMap<String, bool>) {
    let Some(Value::Object(document)) = read_json(path) else { return; };
    let Some(Value::Object(overrides)) = document.get("enabledPlugins") else { return; };
    for (key, value) in overrides {
        if let Some(on) = value.as_bool() {
            enabled.insert(key.clone(), on);
        }
    }
}

/// The one installed for the project was chosen for it: it wins over the one of the user.
fn applicable_install_path(entries: &[Value], root: &Path) -> Option<PathBuf> {
    let of_project = entries.iter().filter(|entry| is_of_project(entry, root));
    of_project.chain(entries.iter().filter(|entry| is_of_user(entry))).find_map(install_path_of)
}

fn install_path_of(entry: &Value) -> Option<PathBuf> {
    entry.get("installPath")?.as_str().map(PathBuf::from).filter(|path| path.is_absolute())
}

fn is_of_project(entry: &Value, root: &Path) -> bool {
    let project = entry.get("projectPath").and_then(Value::as_str).map(Path::new);
    project.is_some_and(|project| project.is_absolute() && same_dir(project, root))
}

fn is_of_user(entry: &Value) -> bool {
    entry.get("projectPath").is_none_or(Value::is_null) && matches!(entry.get("scope").and_then(Value::as_str), None | Some("user"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_project_is_no_project_and_a_relative_one_is_of_nobody() {
        let of_user = serde_json::json!({"scope": "user", "projectPath": null, "installPath": "/p"});
        let relative = serde_json::json!({"projectPath": ".", "installPath": "/p"});
        let here = std::env::current_dir().unwrap();
        assert_eq!(applicable_install_path(&[of_user], &here), Some(PathBuf::from("/p")));
        assert_eq!(applicable_install_path(&[relative], &here), None);
    }
}
