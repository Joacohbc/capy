//! The skills teach every command of `capy ui`, each in one place, with examples that work.

use capy_core::control::{parse_args, Parsed};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const SKILLS: [&str; 2] = ["capy-ui", "capy-bus"];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The command lines of the code block of a skill.
fn examples(skill: &str) -> Vec<String> {
    let text = std::fs::read_to_string(repo().join("skills").join(skill).join("SKILL.md")).unwrap();
    let block = text.split("```bash\n").nth(1).unwrap().split("\n```\n").next().unwrap();
    block.lines().map(String::from).collect()
}

/// The words that the shell gives to `capy`, without reading the files that the line names.
fn words(line: &str) -> Vec<String> {
    let line = line.replace("$(cat ", "$(echo ").replace(" < ", " # ");
    let out = Command::new("sh").args(["-c", &format!("capy() {{ printf '%s\\0' \"$@\"; }}\n{line}")]).output().unwrap();
    assert!(out.status.success(), "{line}");
    String::from_utf8(out.stdout).unwrap().split_terminator('\0').map(String::from).collect()
}

/// An agent that uses a skill reads it whole.
#[test]
fn a_skill_is_short() {
    for skill in SKILLS {
        let size = std::fs::metadata(repo().join("skills").join(skill).join("SKILL.md")).unwrap().len();
        assert!(size <= 8 * 1024, "{skill}: {size} bytes");
    }
}

#[test]
fn each_command_is_taught_in_one_skill_with_an_example_that_works() {
    let folder = std::env::temp_dir().join(format!("capy-skills-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("src")).unwrap();
    for file in ["src/main.rs", "src/a.rs", "src/b.rs", "plan.md", "menu.png"] {
        std::fs::write(folder.join(file), "").unwrap();
    }
    let mut taught: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for skill in SKILLS {
        for line in examples(skill) {
            let words = words(&line);
            assert_eq!(words[0], "ui", "{line}");
            match parse_args(&words[1..], &folder, "text".as_bytes()) {
                Ok(Parsed::Send { request, .. }) => taught.entry(request.command).or_default().push(skill),
                Ok(Parsed::Help(_)) => panic!("only help: {line}"),
                Err(why) => panic!("{line}\n{why}"),
            }
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
    let catalog: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(repo().join("assets/control/commands.json")).unwrap()).unwrap();
    for command in catalog["commands"].as_array().unwrap() {
        let name = command["name"].as_str().unwrap();
        let mut skills = taught.remove(name).unwrap_or_default();
        skills.dedup();
        let expected = if capy_core::space_memory::COMMANDS.contains(&name) { "capy-bus" } else { "capy-ui" };
        assert_eq!(skills, [expected], "{name}");
    }
    assert!(taught.is_empty(), "{taught:?}");
}
