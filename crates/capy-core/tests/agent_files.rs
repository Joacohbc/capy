use std::path::{Path, PathBuf};

use capy_core::agent_files::{list, AgentFile, Kind, Reader, Scope};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("capy-agent-files-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(path: impl AsRef<Path>, text: &str) {
    let path = path.as_ref();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn put_json(path: impl AsRef<Path>, value: serde_json::Value) {
    put(path, &serde_json::to_string(&value).unwrap());
}

fn path_string(path: impl AsRef<Path>) -> String {
    path.as_ref().to_string_lossy().into_owned()
}

fn write_skill(root: &Path, folder: &str, text: &str) {
    put(root.join(".agents/skills").join(folder).join("SKILL.md"), text);
}

fn write_agent(root: &Path, file: &str, text: &str) {
    put(root.join(".agents/agents").join(file), text);
}

fn desc_of(files: &[AgentFile], name: &str) -> String {
    files
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("missing agent file {name}: {files:?}"))
        .description
        .clone()
}

fn readers(pairs: &[(&str, &str)]) -> Vec<Reader> {
    pairs
        .iter()
        .map(|(agent, folder)| Reader {
            agent: agent.to_string(),
            folder: folder.to_string(),
        })
        .collect()
}

fn file_at<'a>(files: &'a [AgentFile], path: impl AsRef<Path>) -> &'a AgentFile {
    let wanted = path_string(path);
    files
        .iter()
        .find(|file| file.path == wanted)
        .unwrap_or_else(|| panic!("missing file {wanted}: {files:?}"))
}

fn assert_readers(file: &AgentFile, expected: &[(&str, &str)]) {
    assert_eq!(file.readers, readers(expected), "readers of {}", file.path);
}

#[test]
fn lists_skills_and_agents_from_the_three_folders_in_order() {
    let dir = temp_dir("order");
    let root = dir.join("root");
    let home = dir.join("home");

    put(
        root.join(".agents/skills/beta/SKILL.md"),
        "---\nname: Beta\ndescription: d-Beta\n---\n",
    );
    put(
        root.join(".claude/skills/alpha/SKILL.md"),
        "---\nname: alpha\ndescription: d-alpha\n---\n",
    );
    put(
        root.join(".opencode/skills/gamma/SKILL.md"),
        "---\nname: gamma\ndescription: d-gamma\n---\n",
    );
    put(
        root.join(".agents/agents/delta.md"),
        "---\nname: Delta\ndescription: d-Delta\n---\n",
    );
    put(
        root.join(".claude/agents/charlie.md"),
        "---\nname: charlie\ndescription: d-charlie\n---\n",
    );
    put(
        root.join(".opencode/agents/echo.md"),
        "---\nname: Echo\ndescription: d-Echo\n---\n",
    );

    put(
        home.join(".agents/skills/foxtrot/SKILL.md"),
        "---\nname: foxtrot\ndescription: d-foxtrot\n---\n",
    );
    put(
        home.join(".claude/skills/a2/SKILL.md"),
        "---\nname: Alpha\ndescription: d-Alpha\n---\n",
    );
    put(
        home.join(".config/opencode/skills/india/SKILL.md"),
        "---\nname: india\ndescription: d-india\n---\n",
    );
    put(
        home.join(".gemini/config/agents/kilo.md"),
        "---\nname: kilo\ndescription: d-kilo\n---\n",
    );
    put(
        home.join(".claude/agents/lima.md"),
        "---\nname: Lima\ndescription: d-Lima\n---\n",
    );
    put(
        home.join(".config/opencode/agents/mike.md"),
        "---\nname: mike\ndescription: d-mike\n---\n",
    );

    let got: Vec<(Kind, Scope, String, String)> = list(&root, &home)
        .into_iter()
        .map(|f| (f.kind, f.scope, f.name, f.description))
        .collect();
    let entry = |kind, scope, name: &str| (kind, scope, name.to_string(), format!("d-{name}"));
    let expected = vec![
        entry(Kind::Skill, Scope::Space, "alpha"),
        entry(Kind::Skill, Scope::Space, "Beta"),
        entry(Kind::Skill, Scope::Space, "gamma"),
        entry(Kind::Agent, Scope::Space, "charlie"),
        entry(Kind::Agent, Scope::Space, "Delta"),
        entry(Kind::Agent, Scope::Space, "Echo"),
        entry(Kind::Skill, Scope::User, "Alpha"),
        entry(Kind::Skill, Scope::User, "foxtrot"),
        entry(Kind::Skill, Scope::User, "india"),
        entry(Kind::Agent, Scope::User, "kilo"),
        entry(Kind::Agent, Scope::User, "Lima"),
        entry(Kind::Agent, Scope::User, "mike"),
    ];
    assert_eq!(got, expected);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn claude_skills_link_to_agents_skills_lists_each_skill_once() {
    let dir = temp_dir("claude-link");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    let skill_path = root.join(".agents/skills/foo/SKILL.md");
    put(&skill_path, "---\nname: foo\ndescription: linked\n---\n");
    std::fs::create_dir_all(root.join(".claude")).unwrap();
    std::os::unix::fs::symlink("../.agents/skills", root.join(".claude/skills")).unwrap();

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].kind, Kind::Skill);
    assert_eq!(files[0].scope, Scope::Space);
    assert_eq!(files[0].name, "foo");
    assert_eq!(files[0].path, path_string(&skill_path));
    assert_readers(
        &files[0],
        &[
            ("claude", ".claude/skills"),
            ("codex", ".agents/skills"),
            ("agy", ".agents/skills"),
            ("opencode", ".agents/skills"),
            ("opencode", ".claude/skills"),
        ],
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_user_skill_linked_from_claude_skills_lists_once() {
    let dir = temp_dir("user-link");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&root).unwrap();

    let skill_path = home.join(".agents/skills/x/SKILL.md");
    put(&skill_path, "---\nname: x\ndescription: shared\n---\n");
    std::fs::create_dir_all(home.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink("../../.agents/skills/x", home.join(".claude/skills/x")).unwrap();

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].scope, Scope::User);
    assert_eq!(files[0].name, "x");
    assert_eq!(files[0].path, path_string(&skill_path));
    assert_readers(
        &files[0],
        &[
            ("claude", "~/.claude/skills"),
            ("codex", "~/.agents/skills"),
            ("agy", "~/.agents/skills"),
            ("opencode", "~/.agents/skills"),
            ("opencode", "~/.claude/skills"),
        ],
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn two_different_files_with_the_same_name_are_both_listed() {
    let dir = temp_dir("same-name");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    let agents_path = root.join(".agents/skills/same/SKILL.md");
    let claude_path = root.join(".claude/skills/same/SKILL.md");
    put(&agents_path, "---\nname: same\ndescription: first\n---\n");
    put(&claude_path, "---\nname: same\ndescription: second\n---\n");

    let files = list(&root, &home);
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f.name == "same"));
    let mut pairs: Vec<(String, String, Vec<Reader>)> = files
        .into_iter()
        .map(|f| (f.path, f.description, f.readers))
        .collect();
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut expected = vec![
        (
            path_string(&agents_path),
            "first".to_string(),
            readers(&[
                ("codex", ".agents/skills"),
                ("agy", ".agents/skills"),
                ("opencode", ".agents/skills"),
            ]),
        ),
        (
            path_string(&claude_path),
            "second".to_string(),
            readers(&[("claude", ".claude/skills"), ("opencode", ".claude/skills")]),
        ),
    ];
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(pairs, expected);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn root_equal_to_home_lists_everything_once_as_space() {
    let dir = temp_dir("root-home");
    let root = dir.join("both");
    put(
        root.join(".agents/skills/s/SKILL.md"),
        "---\nname: s\ndescription: skill\n---\n",
    );
    put(
        root.join(".agents/agents/a.md"),
        "---\nname: a\ndescription: agent\n---\n",
    );

    let files = list(&root, &root);
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f.scope == Scope::Space));
    assert_eq!(files[0].kind, Kind::Skill);
    assert_eq!(files[0].name, "s");
    assert_eq!(files[1].kind, Kind::Agent);
    assert_eq!(files[1].name, "a");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn descriptions_are_unfolded_and_unquoted() {
    let dir = temp_dir("descriptions");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    write_skill(
        &root,
        "d1",
        "---\nname: d-plain\ndescription: Plain value here\n---\n",
    );
    write_skill(
        &root,
        "d2",
        r#"---
name: d-dq
description: "Say \"hi\" now"
---
"#,
    );
    write_skill(
        &root,
        "d3",
        "---\nname: d-sq\ndescription: 'It''s fine'\n---\n",
    );
    write_skill(
        &root,
        "d4",
        "---\nname: d-fold\ndescription: >-\n  one\n  two\n  three\n---\n",
    );
    write_skill(
        &root,
        "d5",
        "---\nname: d-pipe\ndescription: |\n  line one\n  line two\n---\n",
    );
    write_skill(
        &root,
        "d6",
        "---\nname: d-plain-cont\ndescription: first part\n  second part\n---\n",
    );
    write_skill(
        &root,
        "d7",
        "---\nname: d-colon-hash\ndescription: Use when: a #1 thing\n---\n",
    );
    let long: String = "áéíóúñ😀".chars().cycle().take(1000).collect();
    write_skill(
        &root,
        "d8",
        &format!("---\nname: d-long\ndescription: {long}\n---\n"),
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 8);
    assert_eq!(desc_of(&files, "d-plain"), "Plain value here");
    assert_eq!(desc_of(&files, "d-dq"), r#"Say "hi" now"#);
    assert_eq!(desc_of(&files, "d-sq"), "It's fine");
    assert_eq!(desc_of(&files, "d-fold"), "one two three");
    assert_eq!(desc_of(&files, "d-pipe"), "line one line two");
    assert_eq!(desc_of(&files, "d-plain-cont"), "first part second part");
    assert_eq!(desc_of(&files, "d-colon-hash"), "Use when: a #1 thing");
    let long_desc = desc_of(&files, "d-long");
    assert!(long_desc.chars().count() <= 300);
    assert!(!long_desc.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn missing_or_broken_front_matter_falls_back_to_the_folder_or_file_name() {
    let dir = temp_dir("no-front-matter");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    write_skill(&root, "bare-skill", "Just some text\n");
    write_agent(&root, "bare-agent.md", "Just some text\n");
    write_skill(&root, "noname-skill", "---\ndescription: has desc\n---\n");
    write_agent(
        &root,
        "unclosed.md",
        "---\nname: ghost\ndescription: nope\n",
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 4);
    assert_eq!(desc_of(&files, "bare-skill"), "");
    assert_eq!(desc_of(&files, "bare-agent"), "");
    assert_eq!(desc_of(&files, "noname-skill"), "has desc");
    assert_eq!(desc_of(&files, "unclosed"), "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn metadata_name_does_not_override_the_name() {
    let dir = temp_dir("metadata");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    write_skill(
        &root,
        "meta",
        "---\nname: real-name\nmetadata:\n  name: other\ndescription: done\n---\n",
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "real-name");
    assert_eq!(files[0].description, "done");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn crlf_lines_give_the_same_result_as_lf() {
    let dir = temp_dir("crlf");
    let lf_root = dir.join("lf-root");
    let lf_home = dir.join("lf-home");
    let crlf_root = dir.join("crlf-root");
    let crlf_home = dir.join("crlf-home");
    std::fs::create_dir_all(&lf_home).unwrap();
    std::fs::create_dir_all(&crlf_home).unwrap();

    let lf = "---\nname: crlf-skill\ndescription: folded over\n  two lines\n---\n";
    write_skill(&lf_root, "crlf", lf);
    write_skill(&crlf_root, "crlf", &lf.replace('\n', "\r\n"));

    let summarize = |files: Vec<AgentFile>| -> Vec<(Kind, Scope, String, String)> {
        files
            .into_iter()
            .map(|f| (f.kind, f.scope, f.name, f.description))
            .collect()
    };
    let lf_files = summarize(list(&lf_root, &lf_home));
    let crlf_files = summarize(list(&crlf_root, &crlf_home));
    assert_eq!(lf_files, crlf_files);
    assert_eq!(lf_files.len(), 1);
    assert_eq!(lf_files[0].2, "crlf-skill");
    assert_eq!(lf_files[0].3, "folded over two lines");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn invalid_entries_are_left_out_while_the_rest_stays() {
    let dir = temp_dir("invalid");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    put(
        root.join(".agents/skills/good/SKILL.md"),
        "---\nname: good\ndescription: good one\n---\n",
    );
    put(
        root.join(".agents/agents/ok.md"),
        "---\nname: ok\ndescription: ok one\n---\n",
    );
    std::fs::create_dir_all(root.join(".agents/skills")).unwrap();
    std::os::unix::fs::symlink(
        "missing-target",
        root.join(".agents/skills/broken"),
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".agents/skills/no-skill")).unwrap();
    put(
        root.join(".agents/skills/.system/SKILL.md"),
        "---\nname: hidden\ndescription: dot folder\n---\n",
    );
    put(root.join(".agents/agents/notes.txt"), "not an agent\n");
    std::fs::create_dir_all(root.join(".agents/agents/x.md")).unwrap();

    let files = list(&root, &home);
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, vec!["good", "ok"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn non_utf8_skill_uses_its_folder_name_with_empty_description() {
    let dir = temp_dir("non-utf8");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    let path = root.join(".agents/skills/binary-dir/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"---\nname: bad\ndescription: \xff\xfe\n---\n").unwrap();

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].kind, Kind::Skill);
    assert_eq!(files[0].name, "binary-dir");
    assert_eq!(files[0].description, "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn huge_file_with_long_front_matter_does_not_fail() {
    let dir = temp_dir("huge");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    let mut text = String::from("---\nname: huge-read\ndescription: ");
    text.push_str(&"word ".repeat(4000));
    text.push_str("\n---\n");
    let target: usize = 1024 * 1024;
    text.push_str(&"x".repeat(target.saturating_sub(text.len())));
    assert!(text.len() >= target);
    write_skill(&root, "huge", &text);

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "huge-read");
    assert!(files[0].description.starts_with("word word"));
    assert_eq!(files[0].description.chars().count(), 300);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn six_hundred_skills_in_one_folder_give_five_hundred() {
    let dir = temp_dir("many");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    for i in 0..600 {
        write_skill(
            &root,
            &format!("s{i:03}"),
            &format!("---\nname: skill-{i:03}\n---\n"),
        );
    }

    let files = list(&root, &home);
    assert_eq!(files.len(), 500);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn entry_serializes_to_the_camel_case_json_shape() {
    let dir = temp_dir("json");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    let skill_path = root.join(".agents/skills/json-skill/SKILL.md");
    put(
        &skill_path,
        "---\nname: json-skill\ndescription: json desc\n---\n",
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    let value = serde_json::to_value(&files[0]).unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "kind": "skill",
            "scope": "space",
            "name": "json-skill",
            "description": "json desc",
            "path": path_string(&skill_path),
            "readers": [
                {"agent": "codex", "folder": ".agents/skills"},
                {"agent": "agy", "folder": ".agents/skills"},
                {"agent": "opencode", "folder": ".agents/skills"},
            ],
        })
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn shared_skill_folder_lists_codex_agy_and_opencode() {
    let dir = temp_dir("shared-readers");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let path = root.join(".agents/skills/a/SKILL.md");
    put(&path, "---\nname: a\ndescription: shared\n---\n");

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    let file = &files[0];
    assert_eq!(file.kind, Kind::Skill);
    assert_eq!(file.scope, Scope::Space);
    assert_eq!(file.name, "a");
    assert_eq!(file.path, path_string(&path));
    assert_readers(
        file,
        &[
            ("codex", ".agents/skills"),
            ("agy", ".agents/skills"),
            ("opencode", ".agents/skills"),
        ],
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn claude_skill_folder_lists_claude_and_opencode() {
    let dir = temp_dir("claude-readers");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let path = root.join(".claude/skills/b/SKILL.md");
    put(&path, "---\nname: b\ndescription: claude\n---\n");

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    let file = &files[0];
    assert_eq!(file.kind, Kind::Skill);
    assert_eq!(file.scope, Scope::Space);
    assert_eq!(file.name, "b");
    assert_eq!(file.path, path_string(&path));
    assert_readers(
        file,
        &[
            ("claude", ".claude/skills"),
            ("opencode", ".claude/skills"),
        ],
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn home_skill_has_user_scope_and_home_readers() {
    let dir = temp_dir("home-readers");
    let root = dir.join("root");
    let home = dir.join("home");
    let path = home.join(".claude/skills/c/SKILL.md");
    put(&path, "---\nname: c\ndescription: home\n---\n");

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    let file = &files[0];
    assert_eq!(file.kind, Kind::Skill);
    assert_eq!(file.scope, Scope::User);
    assert_eq!(file.name, "c");
    assert_eq!(file.path, path_string(&path));
    assert_readers(
        file,
        &[
            ("claude", "~/.claude/skills"),
            ("opencode", "~/.claude/skills"),
        ],
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn skill_linked_from_home_keeps_space_scope_and_merges_readers() {
    let dir = temp_dir("home-link-space");
    let root = dir.join("root");
    let home = dir.join("home");
    let space_skill = root.join(".agents/skills/a/SKILL.md");
    put(&space_skill, "---\nname: a\ndescription: linked from home\n---\n");
    std::fs::create_dir_all(home.join(".agents/skills")).unwrap();
    std::os::unix::fs::symlink(
        root.join(".agents/skills/a"),
        home.join(".agents/skills/a"),
    )
    .unwrap();

    let files = list(&root, &home);
    assert_eq!(files.len(), 1, "{files:?}");
    let file = &files[0];
    assert_eq!(file.kind, Kind::Skill);
    assert_eq!(file.scope, Scope::Space);
    assert_eq!(file.name, "a");
    assert_eq!(file.path, path_string(&space_skill));
    assert_readers(
        file,
        &[
            ("codex", ".agents/skills"),
            ("codex", "~/.agents/skills"),
            ("agy", ".agents/skills"),
            ("agy", "~/.agents/skills"),
            ("opencode", ".agents/skills"),
            ("opencode", "~/.agents/skills"),
        ],
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn folders_no_catalogue_agent_reads_are_ignored() {
    let dir = temp_dir("unread-folders");
    let root = dir.join("root");
    let home = dir.join("home");
    put(
        &root.join(".codex/skills/x/SKILL.md"),
        "---\nname: x\ndescription: unread skill\n---\n",
    );
    put(
        &root.join(".codex/agents/x.md"),
        "---\nname: x\ndescription: unread agent\n---\n",
    );
    put(
        &home.join(".agents/agents/x.md"),
        "---\nname: x\ndescription: unread home agent\n---\n",
    );

    let files = list(&root, &home);
    assert!(files.is_empty(), "{files:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn codex_subagent_toml_reads_top_level_fields_and_not_instruction_text() {
    let dir = temp_dir("codex-toml");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let path = root.join(".codex/agents/reviewer.toml");
    put(
        &path,
        r#"name = "reviewer"
description = "Checks \"it\""
developer_instructions = """
name = "other"
description = "wrong"
"""
"#,
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 1, "{files:?}");
    let file = &files[0];
    assert_eq!(file.kind, Kind::Agent);
    assert_eq!(file.scope, Scope::Space);
    assert_eq!(file.name, "reviewer");
    assert_eq!(file.description, r#"Checks "it""#);
    assert_eq!(file.path, path_string(&path));
    assert_readers(file, &[("codex", ".codex/agents")]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn codex_subagent_toml_forms_parse_like_toml() {
    let dir = temp_dir("codex-toml-forms");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();

    let literal = root.join(".codex/agents/literal.toml");
    put(
        &literal,
        "name = 'literal-name'\ndescription = 'keep \\n \"raw\"'\n",
    );
    let multiline = root.join(".codex/agents/multiline.toml");
    put(
        &multiline,
        "name = \"multi\"\ndescription = \"\"\"\nfirst line\n  second line\nthird line\n\"\"\"\n",
    );
    let table = root.join(".codex/agents/table.toml");
    put(
        &table,
        "name = \"before-table\"\ndescription = \"top level\"\n\n[metadata]\nname = \"inside-table\"\ndescription = \"inside table\"\n",
    );
    let no_name = root.join(".codex/agents/no-name.toml");
    put(&no_name, "description = \"just a description\"\n");

    let files = list(&root, &home);
    assert_eq!(files.len(), 4, "{files:?}");
    for (path, name, description) in [
        (&literal, "literal-name", r#"keep \n "raw""#),
        (&multiline, "multi", "first line second line third line"),
        (&table, "before-table", "top level"),
        (&no_name, "no-name", "just a description"),
    ] {
        let file = file_at(&files, path);
        assert_eq!(file.kind, Kind::Agent);
        assert_eq!(file.scope, Scope::Space);
        assert_eq!(file.name, name);
        assert_eq!(file.description, description);
        assert_readers(file, &[("codex", ".codex/agents")]);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn antigravity_subagents_include_folder_agent_md_and_flat_md() {
    let dir = temp_dir("agy-subagents");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let planner = root.join(".agents/agents/planner/agent.md");
    put(&planner, "No front matter here\n");
    let quick = root.join(".agents/agents/quick.md");
    put(
        &quick,
        "---\nname: quick\ndescription: quick one\n---\n",
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 2, "{files:?}");
    let planner_file = file_at(&files, &planner);
    assert_eq!(planner_file.kind, Kind::Agent);
    assert_eq!(planner_file.scope, Scope::Space);
    assert_eq!(planner_file.name, "planner");
    assert_eq!(planner_file.description, "");
    assert_readers(planner_file, &[("agy", ".agents/agents")]);
    let quick_file = file_at(&files, &quick);
    assert_eq!(quick_file.kind, Kind::Agent);
    assert_eq!(quick_file.scope, Scope::Space);
    assert_eq!(quick_file.name, "quick");
    assert_eq!(quick_file.description, "quick one");
    assert_readers(quick_file, &[("agy", ".agents/agents")]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn nested_claude_subagents_are_listed_but_unread_nested_folders_are_not() {
    let dir = temp_dir("nested-agents");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let claude_agent = root.join(".claude/agents/team/qa.md");
    put(
        &claude_agent,
        "---\nname: team-qa\ndescription: team qa\n---\n",
    );
    let unread_agent = root.join(".agents/agents/team/deep/qa.md");
    put(
        &unread_agent,
        "---\nname: deep-qa\ndescription: deep qa\n---\n",
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 1, "{files:?}");
    let file = &files[0];
    assert_eq!(file.kind, Kind::Agent);
    assert_eq!(file.scope, Scope::Space);
    assert_eq!(file.name, "team-qa");
    assert_eq!(file.path, path_string(&claude_agent));
    assert_readers(file, &[("claude", ".claude/agents")]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn claude_subagent_depth_stops_after_four_folders() {
    let dir = temp_dir("agent-depth");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let ok = root.join(".claude/agents/1/2/3/4/ok.md");
    put(&ok, "---\nname: ok\n---\n");
    let too_deep = root.join(".claude/agents/1/2/3/4/5/no.md");
    put(&too_deep, "---\nname: no\n---\n");

    let files = list(&root, &home);
    assert_eq!(files.len(), 1, "{files:?}");
    let file = &files[0];
    assert_eq!(file.kind, Kind::Agent);
    assert_eq!(file.scope, Scope::Space);
    assert_eq!(file.name, "ok");
    assert_eq!(file.path, path_string(&ok));
    assert_readers(file, &[("claude", ".claude/agents")]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn symlink_loop_in_claude_agents_ends_and_lists_a_once() {
    let dir = temp_dir("agent-loop");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let agent = root.join(".claude/agents/a.md");
    put(&agent, "---\nname: a\ndescription: loop\n---\n");
    std::os::unix::fs::symlink(".", root.join(".claude/agents/loop")).unwrap();

    let files = list(&root, &home);
    assert_eq!(files.len(), 1, "{files:?}");
    let file = &files[0];
    assert_eq!(file.kind, Kind::Agent);
    assert_eq!(file.scope, Scope::Space);
    assert_eq!(file.name, "a");
    assert_eq!(file.path, path_string(&agent));
    assert_readers(file, &[("claude", ".claude/agents")]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn claude_agents_cap_holds_across_nested_folders() {
    let dir = temp_dir("agent-cap");
    let root = dir.join("root");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    for i in 0..250 {
        put(
            &root.join(format!(".claude/agents/one/f{i:03}.md")),
            "just an agent\n",
        );
    }
    for i in 250..501 {
        put(
            &root.join(format!(".claude/agents/two/f{i:03}.md")),
            "just an agent\n",
        );
    }

    let files = list(&root, &home);
    assert_eq!(files.len(), 500, "{files:?}");
    assert!(files.iter().all(|file| {
        file.kind == Kind::Agent
            && file.scope == Scope::Space
            && file.readers == readers(&[("claude", ".claude/agents")])
    }));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn antigravity_builtin_skills_are_bundled_with_agy_reader() {
    let dir = temp_dir("agy-bundled");
    let root = dir.join("root");
    let home = dir.join("home");
    let path = home.join(".gemini/antigravity-cli/builtin/skills/memory/SKILL.md");
    put(
        &path,
        "---\nname: memory\ndescription: builtin memory\n---\n",
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 1, "{files:?}");
    let file = &files[0];
    assert_eq!(file.kind, Kind::Skill);
    assert_eq!(file.scope, Scope::Bundled);
    assert_eq!(file.name, "memory");
    assert_eq!(file.description, "builtin memory");
    assert_eq!(file.path, path_string(&path));
    assert_readers(
        file,
        &[("agy", "~/.gemini/antigravity-cli/builtin/skills")],
    );
    let _ = std::fs::remove_dir_all(dir);
}

fn install_standard_plugin(install_path: &Path) {
    put(
        &install_path.join("skills/s/SKILL.md"),
        "---\nname: s\ndescription: plugin skill\n---\n",
    );
    put(
        &install_path.join("agents/r.md"),
        "---\nname: r\ndescription: plugin agent\n---\n",
    );
}

fn setup_standard_plugin(home: &Path) -> PathBuf {
    let install_path = home.join(".claude/plugins/cache/shop/tool/1.0");
    install_standard_plugin(&install_path);
    put_json(
        home.join(".claude/plugins/installed_plugins.json"),
        serde_json::json!({
            "version": 2,
            "plugins": {
                "tool@shop": [{
                    "scope": "user",
                    "installPath": path_string(&install_path)
                }]
            }
        }),
    );
    install_path
}

fn assert_standard_plugin(files: &[AgentFile], install_path: &Path) {
    assert_eq!(
        files.len(),
        2,
        "expected the standard plugin files: {files:?}"
    );
    for (path, kind, name) in [
        (install_path.join("skills/s/SKILL.md"), Kind::Skill, "s"),
        (install_path.join("agents/r.md"), Kind::Agent, "r"),
    ] {
        let file = file_at(files, path);
        assert_eq!(file.kind, kind);
        assert_eq!(file.scope, Scope::Bundled);
        assert_eq!(file.name, name);
        assert_readers(file, &[("claude", "tool@shop")]);
    }
}

#[test]
fn enabled_claude_plugin_lists_skills_and_agents_as_bundled() {
    let dir = temp_dir("plugin-on");
    let root = dir.join("root");
    let home = dir.join("home");
    let install_path = setup_standard_plugin(&home);

    let files = list(&root, &home);
    assert_standard_plugin(&files, &install_path);
    assert_eq!(files[0].kind, Kind::Skill);
    assert_eq!(files[1].kind, Kind::Agent);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn disabled_claude_plugin_is_not_listed() {
    let dir = temp_dir("plugin-off");
    let root = dir.join("root");
    let home = dir.join("home");
    let _ = setup_standard_plugin(&home);
    put_json(
        home.join(".claude/settings.json"),
        serde_json::json!({"enabledPlugins": {"tool@shop": false}}),
    );

    let files = list(&root, &home);
    assert!(files.is_empty(), "{files:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn space_settings_enable_a_plugin_disabled_in_home() {
    let dir = temp_dir("plugin-space-wins");
    let root = dir.join("root");
    let home = dir.join("home");
    let install_path = setup_standard_plugin(&home);
    put_json(
        home.join(".claude/settings.json"),
        serde_json::json!({"enabledPlugins": {"tool@shop": false}}),
    );
    put_json(
        root.join(".claude/settings.json"),
        serde_json::json!({"enabledPlugins": {"tool@shop": true}}),
    );

    let files = list(&root, &home);
    assert_standard_plugin(&files, &install_path);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn space_local_settings_disable_a_plugin_enabled_in_space() {
    let dir = temp_dir("plugin-local-wins");
    let root = dir.join("root");
    let home = dir.join("home");
    let _ = setup_standard_plugin(&home);
    put_json(
        root.join(".claude/settings.json"),
        serde_json::json!({"enabledPlugins": {"tool@shop": true}}),
    );
    put_json(
        root.join(".claude/settings.local.json"),
        serde_json::json!({"enabledPlugins": {"tool@shop": false}}),
    );

    let files = list(&root, &home);
    assert!(files.is_empty(), "{files:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn project_plugin_is_listed_only_for_its_project() {
    let dir = temp_dir("plugin-project");
    let root = dir.join("space");
    let other = dir.join("other");
    let home = dir.join("home");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let install_path = home.join(".claude/plugins/cache/shop/tool/1.0");
    install_standard_plugin(&install_path);
    let write_project_plugin = |project: &Path| {
        put_json(
            home.join(".claude/plugins/installed_plugins.json"),
            serde_json::json!({
                "version": 2,
                "plugins": {
                    "tool@shop": [{
                        "scope": "project",
                        "projectPath": path_string(project),
                        "installPath": path_string(&install_path)
                    }]
                }
            }),
        );
    };

    write_project_plugin(&other);
    let files = list(&root, &home);
    assert!(files.is_empty(), "{files:?}");

    write_project_plugin(&root);
    let files = list(&root, &home);
    assert_standard_plugin(&files, &install_path);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn invalid_plugin_json_is_ignored_and_the_rest_stays() {
    let dir = temp_dir("plugin-invalid-json");
    let root = dir.join("root");
    let home = dir.join("home");
    let normal = root.join(".claude/skills/normal/SKILL.md");
    put(
        &normal,
        "---\nname: normal\ndescription: normal skill\n---\n",
    );
    put(
        &home.join(".claude/plugins/installed_plugins.json"),
        "{ not json",
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 1, "{files:?}");
    let file = &files[0];
    assert_eq!(file.kind, Kind::Skill);
    assert_eq!(file.scope, Scope::Space);
    assert_eq!(file.name, "normal");
    assert_eq!(file.path, path_string(&normal));
    assert_readers(
        file,
        &[
            ("claude", ".claude/skills"),
            ("opencode", ".claude/skills"),
        ],
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bad_plugin_install_paths_are_ignored_and_good_ones_stay() {
    let dir = temp_dir("plugin-bad-paths");
    let root = dir.join("root");
    let home = dir.join("home");
    let normal = root.join(".claude/skills/normal/SKILL.md");
    put(
        &normal,
        "---\nname: normal\ndescription: normal skill\n---\n",
    );
    let good = home.join(".claude/plugins/cache/shop/good/1.0");
    put(
        &good.join("skills/good/SKILL.md"),
        "---\nname: good\ndescription: good plugin\n---\n",
    );
    let relative_skill = "---\nname: rel\ndescription: relative plugin\n---\n";
    put(
        &home.join(".claude/plugins/cache/shop/rel/1.0/skills/rel/SKILL.md"),
        relative_skill,
    );
    put(
        &home.join("cache/shop/rel/1.0/skills/rel/SKILL.md"),
        relative_skill,
    );
    let missing = home.join(".claude/plugins/cache/shop/missing/1.0");
    put_json(
        home.join(".claude/plugins/installed_plugins.json"),
        serde_json::json!({
            "version": 2,
            "plugins": {
                "good@shop": [{
                    "scope": "user",
                    "installPath": path_string(&good)
                }],
                "relative@shop": [{
                    "scope": "user",
                    "installPath": "cache/shop/rel/1.0"
                }],
                "missing@shop": [{
                    "scope": "user",
                    "installPath": path_string(&missing)
                }]
            }
        }),
    );

    let files = list(&root, &home);
    assert_eq!(files.len(), 2, "{files:?}");
    let normal_file = file_at(&files, &normal);
    assert_eq!(normal_file.kind, Kind::Skill);
    assert_eq!(normal_file.scope, Scope::Space);
    assert_eq!(normal_file.name, "normal");
    let good_file = file_at(&files, &good.join("skills/good/SKILL.md"));
    assert_eq!(good_file.kind, Kind::Skill);
    assert_eq!(good_file.scope, Scope::Bundled);
    assert_eq!(good_file.name, "good");
    assert_readers(good_file, &[("claude", "good@shop")]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn files_are_ordered_by_scope_kind_and_case_insensitive_name() {
    let dir = temp_dir("order-scopes");
    let root = dir.join("root");
    let home = dir.join("home");
    put(
        &root.join(".agents/skills/sp-b/SKILL.md"),
        "---\nname: sp-b\ndescription: space skill b\n---\n",
    );
    put(
        &root.join(".claude/skills/Sp-a/SKILL.md"),
        "---\nname: Sp-a\ndescription: space skill a\n---\n",
    );
    put(
        &root.join(".agents/agents/sp-z.md"),
        "---\nname: sp-z\ndescription: space agent z\n---\n",
    );
    put(
        &root.join(".claude/agents/sp-d.md"),
        "---\nname: sp-d\ndescription: space agent d\n---\n",
    );
    put(
        &home.join(".agents/skills/us-b/SKILL.md"),
        "---\nname: us-b\ndescription: user skill b\n---\n",
    );
    put(
        &home.join(".claude/skills/Us-a/SKILL.md"),
        "---\nname: Us-a\ndescription: user skill a\n---\n",
    );
    put(
        &home.join(".gemini/config/agents/us-z.md"),
        "---\nname: us-z\ndescription: user agent z\n---\n",
    );
    put(
        &home.join(".claude/agents/us-d.md"),
        "---\nname: us-d\ndescription: user agent d\n---\n",
    );
    let install_path = home.join(".claude/plugins/cache/shop/pkg/1.0");
    put(
        &install_path.join("skills/pkg-b/SKILL.md"),
        "---\nname: pkg-b\ndescription: bundled skill b\n---\n",
    );
    put(
        &install_path.join("skills/Pkg-a/SKILL.md"),
        "---\nname: Pkg-a\ndescription: bundled skill a\n---\n",
    );
    put(
        &install_path.join("agents/pkg-z.md"),
        "---\nname: pkg-z\ndescription: bundled agent z\n---\n",
    );
    put(
        &install_path.join("agents/Pkg-d.md"),
        "---\nname: Pkg-d\ndescription: bundled agent d\n---\n",
    );
    put_json(
        home.join(".claude/plugins/installed_plugins.json"),
        serde_json::json!({
            "version": 2,
            "plugins": {
                "pkg@shop": [{
                    "scope": "user",
                    "installPath": path_string(&install_path)
                }]
            }
        }),
    );

    let got: Vec<(Scope, Kind, String)> = list(&root, &home)
        .into_iter()
        .map(|file| (file.scope, file.kind, file.name))
        .collect();
    let entry = |scope, kind, name: &str| (scope, kind, name.to_string());
    let expected = vec![
        entry(Scope::Space, Kind::Skill, "Sp-a"),
        entry(Scope::Space, Kind::Skill, "sp-b"),
        entry(Scope::Space, Kind::Agent, "sp-d"),
        entry(Scope::Space, Kind::Agent, "sp-z"),
        entry(Scope::User, Kind::Skill, "Us-a"),
        entry(Scope::User, Kind::Skill, "us-b"),
        entry(Scope::User, Kind::Agent, "us-d"),
        entry(Scope::User, Kind::Agent, "us-z"),
        entry(Scope::Bundled, Kind::Skill, "Pkg-a"),
        entry(Scope::Bundled, Kind::Skill, "pkg-b"),
        entry(Scope::Bundled, Kind::Agent, "Pkg-d"),
        entry(Scope::Bundled, Kind::Agent, "pkg-z"),
    ];
    assert_eq!(got, expected);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_space_in_the_home_reads_the_folders_of_both_and_writes_each_once() {
    let dir = temp_dir("home-space");
    let home = dir.join("home");
    write_skill(&home, "both", "---\nname: both\n---\n");
    put(home.join(".gemini/config/agents/only-home.md"), "---\nname: only-home\n---\n");

    let files = list(&home, &home);
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files.iter().all(|file| file.scope == Scope::Space));
    assert_readers(
        &files[0],
        &[("codex", ".agents/skills"), ("agy", ".agents/skills"), ("opencode", ".agents/skills")],
    );
    assert_readers(&files[1], &[("agy", ".gemini/config/agents")]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_antigravity_subagent_can_be_a_linked_folder() {
    let dir = temp_dir("agy-linked");
    let (root, home) = (dir.join("root"), dir.join("home"));
    put(root.join("shared/planner/agent.md"), "---\nname: planner\n---\n");
    std::fs::create_dir_all(root.join(".agents/agents")).unwrap();
    std::os::unix::fs::symlink("../../shared/planner", root.join(".agents/agents/planner")).unwrap();

    let files = list(&root, &home);
    assert_eq!(files.len(), 1, "{files:?}");
    assert_readers(&files[0], &[("agy", ".agents/agents")]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_plugin_installed_for_the_space_wins_over_the_one_of_the_user() {
    let dir = temp_dir("plugin-twice");
    let (root, home) = (dir.join("root"), dir.join("home"));
    std::fs::create_dir_all(&root).unwrap();
    let (old, new) = (dir.join("p/1.0"), dir.join("p/2.0"));
    install_standard_plugin(&old);
    install_standard_plugin(&new);
    put_json(
        home.join(".claude/plugins/installed_plugins.json"),
        serde_json::json!({"version": 2, "plugins": {"tool@shop": [
            {"scope": "user", "installPath": path_string(&old)},
            {"scope": "project", "projectPath": path_string(&root), "installPath": path_string(&new)},
        ]}}),
    );

    assert_standard_plugin(&list(&root, &home), &new);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_plugin_with_a_project_and_no_scope_is_only_of_that_project() {
    let dir = temp_dir("plugin-no-scope");
    let (root, home) = (dir.join("root"), dir.join("home"));
    std::fs::create_dir_all(&root).unwrap();
    let install_path = dir.join("p/1.0");
    install_standard_plugin(&install_path);
    let install_for = |project: &Path| {
        let entry = serde_json::json!({"projectPath": path_string(project), "installPath": path_string(&install_path)});
        put_json(home.join(".claude/plugins/installed_plugins.json"), serde_json::json!({"version": 2, "plugins": {"tool@shop": [entry]}}));
    };

    install_for(&dir.join("other"));
    assert!(list(&root, &home).is_empty());
    install_for(&root);
    assert_standard_plugin(&list(&root, &home), &install_path);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_name_of_a_plugin_is_cleaned_and_cut() {
    let dir = temp_dir("plugin-name");
    let (root, home) = (dir.join("root"), dir.join("home"));
    let install_path = dir.join("p/1.0");
    install_standard_plugin(&install_path);
    let key = format!("bad\u{202e}\n{}", "x".repeat(5000));
    put_json(
        home.join(".claude/plugins/installed_plugins.json"),
        serde_json::json!({"version": 2, "plugins": {key: [{"scope": "user", "installPath": path_string(&install_path)}]}}),
    );

    let files = list(&root, &home);
    let shown = &files[0].readers[0].folder;
    assert!(shown.starts_with("bad x") && shown.chars().count() <= 300, "{shown}");
    let _ = std::fs::remove_dir_all(dir);
}
