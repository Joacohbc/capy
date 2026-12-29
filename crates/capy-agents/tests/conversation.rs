//! Finding the conversation of a running agent, with the folder layouts of the installed versions
//! (Claude Code 2.1.358, Codex 0.169, Antigravity 1.6.5, OpenCode 2.6.7).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use capy_agents::{claude_project_name, custom_config_dir, find_conversation, AgentProcess, Conversation, Source};

const A: &str = "11111111-aaaa-4aaa-8aaa-111111111111";
const B: &str = "22222222-bbbb-4bbb-8bbb-222222222222";

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("capy-conversation-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, path: &str, content: &str) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn write_old(&self, path: &str, content: &str) {
        let file = fs::File::options().write(true).open(self.write(path, content)).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
    }

    fn process(&self, cwd: &str) -> AgentProcess {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        AgentProcess { pid: 42, start_time: Some("777".into()), cwd: Some(cwd.into()), home: self.0.clone(), since_unix: now - 60, ..AgentProcess::default() }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn found(id: &str, source: Source) -> Option<Conversation> {
    Some(Conversation { id: id.into(), source })
}

fn session(pid: u32, id: &str, start: &str) -> String {
    format!(r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/work","procStart":"{start}","status":"idle","future":1}}"#)
}

fn rollout(id: &str, cwd: &str) -> String {
    let filler = "x".repeat(20_000);
    format!("{{\"type\":\"session_meta\",\"payload\":{{\"base_instructions\":{{\"text\":\"{filler}\"}},\"id\":\"{id}\",\"cwd\":\"{cwd}\"}}}}\n{{\"type\":\"other\"}}\n")
}

#[test]
fn claude_reads_its_own_entry_in_the_registry() {
    let home = Home::new();
    home.write(".claude/sessions/42.json", &session(42, A, "777"));
    home.write(".claude/sessions/43.json", &session(43, B, "888"));
    let mut process = home.process("/work");
    process.args = vec!["claude".into(), "--resume".into(), B.into()];
    assert_eq!(find_conversation("claude", &process), found(A, Source::Registry), "after /clear the arguments are out of date");
}

#[test]
fn a_registry_entry_of_another_process_or_broken_is_ignored() {
    for content in [session(42, A, "1"), session(41, A, "777"), "{".into(), "[]".into(), session(42, "../../etc", "777")] {
        let home = Home::new();
        home.write(".claude/sessions/42.json", &content);
        let mut process = home.process("/work");
        assert_eq!(find_conversation("claude", &process), None, "{content}");
        process.args = vec!["claude".into(), format!("--resume={B}")];
        assert_eq!(find_conversation("claude", &process), found(B, Source::Arguments), "{content}");
    }
}

#[test]
fn each_claude_uses_its_own_configuration_folder() {
    let home = Home::new();
    home.write(".claude/sessions/42.json", &session(42, A, "777"));
    home.write("other/sessions/42.json", &session(42, B, "777"));
    let mut process = home.process("/work");
    assert_eq!(find_conversation("claude", &process), found(A, Source::Registry));
    process.config_env = Some(home.0.join("other").to_string_lossy().into_owned());
    assert_eq!(find_conversation("claude", &process), found(B, Source::Registry));
}

#[test]
fn only_a_safe_and_different_configuration_folder_is_reported() {
    let home = Home::new();
    let with = |agent: &str, value: Option<String>| custom_config_dir(agent, &AgentProcess { config_env: value, ..home.process("/work") });
    let default = home.0.join(".claude").to_string_lossy().into_owned();
    assert_eq!(with("claude", None), None);
    assert_eq!(with("claude", Some(default.clone())), None);
    assert_eq!(with("claude", Some(format!("{default}/"))), None, "a trailing slash is the same folder");
    assert_eq!(with("claude", Some("/data/it's mine".into())), Some("/data/it's mine".into()));
    assert_eq!(with("codex", Some(default.clone())), Some(default.into()));
    for bad in ["", "relative/dir", "/data/a\nb", "/data/a\x1b[0m", "/data/../etc"] {
        assert_eq!(with("claude", Some(bad.into())), None, "{bad:?}");
    }
    assert_eq!(with("agy", Some("/data".into())), None, "it has no such variable");
    assert_eq!(with("mine", Some("/data".into())), None);
}

#[test]
fn claude_names_project_folders_like_the_program() {
    for (cwd, name) in [("/home/u/my_app", "-home-u-my-app"), ("/a b/ñu.x", "-a-b--u-x"), ("/a/B9", "-a-B9")] {
        assert_eq!(claude_project_name(Path::new(cwd)), name);
        let home = Home::new();
        home.write(&format!(".claude/projects/{name}/{A}.jsonl"), "{}");
        assert_eq!(find_conversation("claude", &home.process(cwd)), found(A, Source::Disk), "{cwd}");
    }
}

#[test]
fn disk_needs_exactly_one_recent_conversation() {
    let home = Home::new();
    home.write_old(&format!(".claude/projects/-work/{B}.jsonl"), "{}");
    assert_eq!(find_conversation("claude", &home.process("/work")), None, "older than the agent");
    home.write(&format!(".claude/projects/-work/{A}.jsonl"), "{}");
    assert_eq!(find_conversation("claude", &home.process("/work")), found(A, Source::Disk));
    home.write(&format!(".claude/projects/-work/{B}.jsonl"), "{}");
    assert_eq!(find_conversation("claude", &home.process("/work")), None);
}

#[test]
fn codex_prefers_the_file_it_has_open() {
    let home = Home::new();
    let open = home.write(&format!(".codex/sessions/2026/12/29/rollout-2026-12-29T10-00-00-{A}.jsonl"), &rollout(A, "/work"));
    let mut process = home.process("/work");
    process.args = vec!["codex".into(), "resume".into(), B.into()];
    assert_eq!(find_conversation("codex", &process), found(B, Source::Arguments));
    process.open_files = vec!["/dev/null".into(), open.clone(), open];
    assert_eq!(find_conversation("codex", &process), found(A, Source::OpenFile));
}

#[test]
fn a_codex_with_several_conversations_open_is_not_guessed() {
    let home = Home::new();
    let file = |id: &str| home.write(&format!(".codex/sessions/2026/12/29/rollout-2026-12-29T10-00-00-{id}.jsonl"), &rollout(id, "/work"));
    let mut process = home.process("/work");
    process.open_files = vec![file(A), file(B)];
    assert_eq!(find_conversation("codex", &process), None);
}

#[test]
fn codex_on_disk_belongs_to_the_folder_in_its_first_line() {
    let home = Home::new();
    home.write(&format!(".codex/sessions/2026/12/28/rollout-2026-12-28T23-59-00-{A}.jsonl"), &rollout(A, "/work"));
    home.write(&format!(".codex/sessions/2026/12/29/rollout-2026-12-29T00-01-00-{B}.jsonl"), &rollout(B, "/other"));
    assert_eq!(find_conversation("codex", &home.process("/work")), found(A, Source::Disk), "started before midnight");
    assert_eq!(find_conversation("codex", &home.process("/other")), found(B, Source::Disk));
    assert_eq!(find_conversation("codex", &home.process("/third")), None);
    let mut process = home.process("/work");
    process.config_env = Some(home.0.join("empty").to_string_lossy().into_owned());
    assert_eq!(find_conversation("codex", &process), None, "its folder is another one");
}

#[test]
fn antigravity_uses_its_folder_map_only_for_a_conversation_of_this_run() {
    let home = Home::new();
    let map = format!(r#"{{"/work":"{A}","/other":"{B}"}}"#);
    home.write(".gemini/antigravity-cli/cache/last_conversations.json", &map);
    assert_eq!(find_conversation("agy", &home.process("/work")), None, "the map still names the previous conversation");
    home.write(&format!(".gemini/antigravity-cli/brain/{A}/transcript.jsonl"), "{}");
    assert_eq!(find_conversation("agy", &home.process("/work")), found(A, Source::Disk));
    assert_eq!(find_conversation("agy", &home.process("/third")), None);
    let mut process = home.process("/work");
    process.args = vec!["agy".into(), format!("--conversation={B}")];
    assert_eq!(find_conversation("agy", &process), found(B, Source::Arguments));
    process.args.clear();
    process.open_files = vec![home.0.join(format!(".gemini/antigravity-cli/brain/{B}/x"))];
    assert_eq!(find_conversation("agy", &process), found(B, Source::OpenFile));
}

#[test]
fn opencode_only_from_its_arguments() {
    let home = Home::new();
    let mut process = home.process("/work");
    assert_eq!(find_conversation("opencode", &process), None);
    process.args = vec!["opencode".into(), "-s".into(), "ses_abc123".into()];
    assert_eq!(find_conversation("opencode", &process), found("ses_abc123", Source::Arguments));
}

#[test]
fn unsafe_ids_and_unknown_agents_give_nothing() {
    let home = Home::new();
    let mut process = home.process("/work");
    process.args = vec!["claude".into(), "--resume".into(), "a;rm -rf /".into()];
    assert_eq!(find_conversation("claude", &process), None);
    process.args = vec!["claude".into(), "--resume".into(), "--continue".into()];
    assert_eq!(find_conversation("claude", &process), None);
    assert_eq!(find_conversation("mine", &process), None);
}

#[test]
fn an_unusable_configuration_folder_never_falls_back_to_the_default_one() {
    let home = Home::new();
    home.write(".claude/sessions/42.json", &session(42, A, "777"));
    home.write(&format!(".claude/projects/-work/{A}.jsonl"), "{}");
    let mut process = home.process("/work");
    process.config_env = Some("relative/dir".into());
    assert_eq!(find_conversation("claude", &process), None);
    process.args = vec!["claude".into(), "--resume".into(), B.into()];
    assert_eq!(find_conversation("claude", &process), found(B, Source::Arguments));
}

#[test]
fn claude_folders_that_share_a_name_are_told_apart_by_their_content() {
    let home = Home::new();
    let line = |cwd: &str| format!("{{\"type\":\"summary\"}}\n{{\"type\":\"user\",\"cwd\":\"{cwd}\"}}\n");
    home.write(&format!(".claude/projects/-work-a-b/{A}.jsonl"), &line("/work/a b"));
    assert_eq!(find_conversation("claude", &home.process("/work/a_b")), None);
    assert_eq!(find_conversation("claude", &home.process("/work/a b")), found(A, Source::Disk));
}

#[test]
fn a_folder_too_big_to_read_whole_is_not_guessed() {
    let home = Home::new();
    home.write(&format!(".claude/projects/-work/{A}.jsonl"), "{}");
    for i in 0..2_000 {
        home.write_old(&format!(".claude/projects/-work/{i:08}-aaaa-4aaa-8aaa-111111111111.jsonl"), "");
    }
    assert_eq!(find_conversation("claude", &home.process("/work")), None);
}

#[test]
fn special_files_do_not_block_the_search() {
    let home = Home::new();
    let sessions = home.0.join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    let status = std::process::Command::new("mkfifo").arg(sessions.join("42.json")).status().unwrap();
    assert!(status.success());
    assert_eq!(find_conversation("claude", &home.process("/work")), None);
    let real = home.write("real.json", &session(43, A, "777"));
    std::os::unix::fs::symlink(real, sessions.join("43.json")).unwrap();
    assert_eq!(find_conversation("claude", &AgentProcess { pid: 43, ..home.process("/work") }), None);
}
