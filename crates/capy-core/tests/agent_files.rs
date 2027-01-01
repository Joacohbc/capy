use std::path::{Path, PathBuf};

use capy_core::agent_files::{list, AgentFile, Kind, Scope};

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
        root.join(".codex/skills/gamma/SKILL.md"),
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
        root.join(".codex/agents/echo.md"),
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
        home.join(".codex/skills/india/SKILL.md"),
        "---\nname: india\ndescription: d-india\n---\n",
    );
    put(
        home.join(".agents/agents/kilo.md"),
        "---\nname: kilo\ndescription: d-kilo\n---\n",
    );
    put(
        home.join(".claude/agents/lima.md"),
        "---\nname: Lima\ndescription: d-Lima\n---\n",
    );
    put(
        home.join(".codex/agents/mike.md"),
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
    std::os::unix::fs::symlink("../.agents/skills/x", home.join(".claude/skills/x")).unwrap();

    let files = list(&root, &home);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].scope, Scope::User);
    assert_eq!(files[0].name, "x");
    assert_eq!(files[0].path, path_string(&skill_path));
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
    let mut pairs: Vec<(String, String)> = files.into_iter().map(|f| (f.path, f.description)).collect();
    pairs.sort();
    let mut expected = vec![
        (path_string(&agents_path), "first".to_string()),
        (path_string(&claude_path), "second".to_string()),
    ];
    expected.sort();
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
    assert!(
        files[0].name == "huge-read" || files[0].name == "huge",
        "unexpected name {}",
        files[0].name
    );
    assert!(files[0].description.chars().count() <= 300);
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
        })
    );
    let _ = std::fs::remove_dir_all(dir);
}
