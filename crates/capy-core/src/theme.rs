//! VS Code color theme loading: JSONC parsing, `include` chains and lookup by label in installed
//! VS Code extensions.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

const MAX_INCLUDE_DEPTH: usize = 8;

/// Strips `//` and `/* */` comments and trailing commas, leaving string contents untouched.
pub fn strip_jsonc(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match (c, chars.get(i + 1)) {
            ('"', _) => {
                in_string = true;
                out.push(c);
                i += 1;
            }
            ('/', Some('/')) => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            ('/', Some('*')) => {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i += 2;
            }
            (',', _) => {
                let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
                if !matches!(next, Some('}') | Some(']')) {
                    out.push(c);
                }
                i += 1;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

pub fn parse_jsonc(text: &str) -> Result<Value, String> {
    serde_json::from_str(&strip_jsonc(text)).map_err(|e| e.to_string())
}

/// Loads a theme file following `include`; returns `{ name, type, colors, tokenColors }`.
pub fn load_theme(path: &Path) -> Result<Value, String> {
    let mut chain = Vec::new();
    let mut current = Some(path.to_path_buf());
    while let Some(p) = current.take() {
        if chain.len() >= MAX_INCLUDE_DEPTH {
            return Err("include demasiado profundo".into());
        }
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let value = parse_jsonc(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        current = value.get("include").and_then(Value::as_str).map(|inc| p.parent().unwrap_or(Path::new("/")).join(inc));
        chain.push(value);
    }
    let mut colors = Map::new();
    let mut tokens = Vec::new();
    let mut kind = None;
    let mut name = None;
    for layer in chain.iter().rev() {
        if let Some(c) = layer.get("colors").and_then(Value::as_object) {
            colors.extend(c.clone());
        }
        if let Some(t) = layer.get("tokenColors").and_then(Value::as_array) {
            tokens.extend(t.iter().cloned());
        }
        kind = layer.get("type").and_then(Value::as_str).map(str::to_owned).or(kind);
        name = layer.get("name").and_then(Value::as_str).map(str::to_owned).or(name);
    }
    Ok(serde_json::json!({ "name": name, "type": kind.unwrap_or_else(|| "dark".into()), "colors": colors, "tokenColors": tokens }))
}

/// Resolves a `settings.json` theme value: a path (absolute, `~/`, or relative to the config
/// folder's `themes/`) or the label of a theme contributed by an installed VS Code extension.
pub fn find_theme(value: &str, config_dir: &Path, home: &Path) -> Option<PathBuf> {
    let expanded = value.strip_prefix("~/").map(|rest| home.join(rest)).unwrap_or_else(|| PathBuf::from(value));
    let candidates = [expanded.clone(), config_dir.join("themes").join(value), config_dir.join("themes").join(format!("{value}.json"))];
    if let Some(found) = candidates.into_iter().find(|p| p.is_absolute() && p.is_file()) {
        return Some(found);
    }
    extension_dirs(home).into_iter().find_map(|dir| theme_in_extensions(&dir, value))
}

fn extension_dirs(home: &Path) -> Vec<PathBuf> {
    [".vscode/extensions", ".vscode-oss/extensions", ".cursor/extensions", ".windsurf/extensions"]
        .iter()
        .map(|d| home.join(d))
        .filter(|d| d.is_dir())
        .collect()
}

fn theme_in_extensions(dir: &Path, label: &str) -> Option<PathBuf> {
    let wanted = label.to_lowercase();
    for ext in std::fs::read_dir(dir).ok()?.flatten() {
        let Ok(text) = std::fs::read_to_string(ext.path().join("package.json")) else { continue };
        let Ok(pkg) = parse_jsonc(&text) else { continue };
        let Some(themes) = pkg.pointer("/contributes/themes").and_then(Value::as_array) else { continue };
        for theme in themes {
            let matches = ["label", "id"].iter().any(|k| theme.get(*k).and_then(Value::as_str).is_some_and(|v| v.to_lowercase() == wanted));
            if let (true, Some(path)) = (matches, theme.get("path").and_then(Value::as_str)) {
                return Some(ext.path().join(path));
            }
        }
    }
    None
}

/// Lists theme labels contributed by installed VS Code extensions (for the palette).
pub fn installed_themes(home: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for dir in extension_dirs(home) {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for ext in entries.flatten() {
            let Ok(text) = std::fs::read_to_string(ext.path().join("package.json")) else { continue };
            let Ok(pkg) = parse_jsonc(&text) else { continue };
            for theme in pkg.pointer("/contributes/themes").and_then(Value::as_array).into_iter().flatten() {
                if let Some(label) = theme.get("label").and_then(Value::as_str) {
                    out.push(label.to_owned());
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_comments_and_trailing_commas_outside_strings() {
        let text = r#"{ // c
          "a": "http://x // not a comment", /* block */
          "b": [1, 2,],
        }"#;
        let v = parse_jsonc(text).unwrap();
        assert_eq!(v["a"], "http://x // not a comment");
        assert_eq!(v["b"], serde_json::json!([1, 2]));
    }

    #[test]
    fn include_chain_merges_with_child_overriding() {
        let dir = std::env::temp_dir().join(format!("capy-theme-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ext/themes")).unwrap();
        std::fs::write(dir.join("ext/themes/base.json"), r##"{"type":"light","colors":{"a":"#111","b":"#222"},"tokenColors":[{"scope":"x"}]}"##).unwrap();
        std::fs::write(dir.join("ext/themes/child.json"), r##"{"name":"Child","include":"./base.json","colors":{"b":"#333"},"tokenColors":[{"scope":"y"}]}"##).unwrap();
        let theme = load_theme(&dir.join("ext/themes/child.json")).unwrap();
        assert_eq!(theme["colors"]["a"], "#111");
        assert_eq!(theme["colors"]["b"], "#333");
        assert_eq!(theme["type"], "light");
        assert_eq!(theme["tokenColors"].as_array().unwrap().len(), 2);

        std::fs::write(dir.join("ext/package.json"), r#"{"contributes":{"themes":[{"label":"My Child","path":"./themes/child.json"}]}}"#).unwrap();
        std::fs::create_dir_all(dir.join("home/.vscode/extensions")).unwrap();
        let link = dir.join("home/.vscode/extensions/me.child-1.0");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(dir.join("ext"), &link).unwrap();
        let found = find_theme("my child", &dir.join("cfg"), &dir.join("home")).unwrap();
        assert!(found.ends_with("themes/child.json"));
        assert_eq!(installed_themes(&dir.join("home")), vec!["My Child".to_string()]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
