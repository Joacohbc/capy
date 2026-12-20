use crate::archive::{self, Payload, PayloadAsset};
use crate::{history, remove_orphans, stage_dir};
use serde_json::json;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("capy-note-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("stage/assets")).unwrap();
    dir
}

fn payload(text: &str, assets: Vec<PayloadAsset>) -> Payload {
    let doc = json!({ "version": 3, "title": "Test", "blocks": [{ "id": "b1", "type": "paragraph", "children": [{ "type": "text", "text": text }] }] });
    Payload { markdown: format!("{text}\n"), doc_json: doc.to_string(), meta: r#"{"version":3,"custom":1}"#.into(), title: "Test".into(), assets }
}

#[test]
fn pack_then_unpack_keeps_document_assets_and_unknown_meta() {
    let dir = temp("roundtrip");
    let stage = dir.join("stage");
    fs::write(stage.join("assets/a1.png"), b"\x89PNGfake").unwrap();
    let target = dir.join("note.capynote");
    let p = payload("hola", vec![PayloadAsset { staged_name: "a1.png".into(), export_name: "01-shot.png".into() }]);
    archive::pack(&target, &stage, &p, None).unwrap();

    let out = dir.join("out");
    let contents = archive::unpack(&target, &out).unwrap();
    assert_eq!(contents.title, "Test");
    assert_eq!(contents.markdown, "hola\n");
    let doc: serde_json::Value = serde_json::from_str(contents.doc_json.as_deref().unwrap()).unwrap();
    assert_eq!(doc["blocks"][0]["children"][0]["text"], "hola");
    let meta: serde_json::Value = serde_json::from_str(&contents.meta).unwrap();
    assert_eq!(meta["custom"], 1);
    assert_eq!(meta["app"], "capy");
    assert_eq!(contents.assets.len(), 1);
    assert_eq!(contents.assets[0].archive_path, "assets/01-shot.png");
    assert_eq!(fs::read(out.join("assets").join(&contents.assets[0].staged_name)).unwrap(), b"\x89PNGfake");
    assert!(!contents.has_history);
}

#[test]
fn unpack_rejects_paths_that_escape() {
    let dir = temp("escape");
    let target = dir.join("evil.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    zip.start_file("../evil.txt", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(b"x").unwrap();
    zip.finish().unwrap();
    let err = archive::unpack(&target, &dir.join("out")).unwrap_err();
    assert!(err.contains("insegura"), "{err}");
}

#[test]
fn pack_refuses_asset_names_with_separators() {
    let dir = temp("names");
    let p = payload("x", vec![PayloadAsset { staged_name: "a.png".into(), export_name: "../a.png".into() }]);
    assert!(archive::pack(&dir.join("n.capynote"), &dir.join("stage"), &p, None).is_err());
    assert!(!dir.join("n.capynote").exists());
}

#[test]
fn create_makes_an_empty_note_once() {
    let dir = temp("create");
    let target = dir.join("ideas.capynote");
    archive::create(&target, &dir).unwrap();
    let contents = archive::unpack(&target, &dir.join("out")).unwrap();
    assert_eq!(contents.title, "ideas");
    let doc: serde_json::Value = serde_json::from_str(contents.doc_json.as_deref().unwrap()).unwrap();
    assert_eq!(doc["blocks"][0]["type"], "paragraph");
    assert!(archive::create(&target, &dir).is_err());
}

#[test]
fn merged_meta_keeps_newer_versions() {
    let meta = archive::merged_meta(r#"{"version": 4, "x": true}"#, " T ", 5).unwrap();
    let expected = serde_json::to_string_pretty(&json!({ "version": 4, "x": true, "title": "T", "updatedAt": 5, "app": "capy" })).unwrap();
    assert_eq!(meta, expected);
}

#[test]
fn merged_meta_matches_old_pretty_format_for_nested_values() {
    let previous = r#"{"version":3,"empty":{},"list":[],"obj":{"a":[true,false,null,"x"]},"n":1.5}"#;
    let got = archive::merged_meta(previous, "T", 7).unwrap();
    let mut old: serde_json::Map<String, serde_json::Value> = serde_json::from_str::<serde_json::Value>(previous).unwrap().as_object().unwrap().clone();
    old.insert("version".into(), json!(3));
    old.insert("title".into(), json!("T"));
    old.insert("updatedAt".into(), json!(7));
    old.insert("app".into(), json!("capy"));
    let expected = serde_json::to_string_pretty(&serde_json::Value::Object(old)).unwrap();
    assert_eq!(got, expected);
}

#[test]
fn draft_memory_uses_doc_and_dom_estimate() {
    let dir = temp("draft-mem");
    let draft = dir.join("draft.json");
    let cells: Vec<&str> = vec!["[]"; 100];
    let content = format!(r#"{{"path":"/a.capynote","doc":{{"blocks":[{{"type":"table","rows":[[{}]]}}]}},"savedJson":""}}"#, cells.join(","));
    fs::write(&draft, content).unwrap();
    let needed = archive::draft_memory_needed(&draft).unwrap();
    assert!(needed >= 100 * archive::DOM_NODE_COST, "{needed}");
}

#[test]
fn json_header_treats_duplicate_version_as_future_and_arrays_as_v3() {
    let header = archive::JsonHeader::parse(r#"{"version":5,"version":3,"title":"A","title":"B"}"#).unwrap();
    assert!(header.version > archive::MAX_DOC_VERSION);
    assert_eq!(header.title, "A");
    let header = archive::JsonHeader::parse(r#"[1,2,3]"#).unwrap();
    assert_eq!(header.version, archive::FORMAT_VERSION);
    assert_eq!(header.title, "");
    let header = archive::JsonHeader::parse(r#"{"title":"Sin","version":4}"#).unwrap();
    assert_eq!(header.version, 4);
    assert_eq!(header.title, "Sin");
}

#[test]
fn duplicate_version_in_doc_or_meta_marks_the_note_future() {
    let dir = temp("duplicate-version");
    for (name, meta, doc) in [
        ("dup-doc.capynote", r#"{"version":3,"title":"D"}"#, r#"{"version":3,"version":5,"blocks":[]}"#),
        ("dup-meta.capynote", r#"{"version":3,"version":5,"title":"D"}"#, r#"{"version":3,"blocks":[]}"#),
    ] {
        let target = dir.join(name);
        let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("meta.json", opts).unwrap();
        zip.write_all(meta.as_bytes()).unwrap();
        zip.start_file("doc.json", opts).unwrap();
        zip.write_all(doc.as_bytes()).unwrap();
        zip.finish().unwrap();
        assert!(archive::source_version(&target) > archive::MAX_DOC_VERSION, "{name}");
        let contents = archive::unpack(&target, &dir.join(format!("{name}-out"))).unwrap();
        assert!(contents.source_version > archive::MAX_DOC_VERSION, "{name}");
    }
}

#[test]
fn media_limits_depend_on_the_kind() {
    assert_eq!(archive::media_limit("a.PNG"), Some(archive::MAX_IMAGE_BYTES));
    assert_eq!(archive::media_limit("clip.mp4"), Some(archive::MAX_ASSET_BYTES));
    assert_eq!(archive::media_limit("voz.opus"), Some(archive::MAX_AUDIO_BYTES));
    assert_eq!(archive::media_limit("x.exe"), None);
    assert_eq!(archive::media_limit("noext"), None);
    assert_eq!(archive::asset_limit("a.PNG"), archive::MAX_IMAGE_BYTES);
    assert_eq!(archive::asset_limit("clip.mp4"), archive::MAX_ASSET_BYTES);
    assert_eq!(archive::asset_limit("voz.opus"), archive::MAX_AUDIO_BYTES);
    assert_eq!(archive::asset_limit("data.bin"), archive::MAX_ASSET_BYTES);
    assert_eq!(archive::asset_limit("noext"), archive::MAX_ASSET_BYTES);
}

#[test]
fn stage_tokens_are_plain() {
    let root = std::path::Path::new("/tmp/r");
    assert!(stage_dir(root, "p-12").is_ok());
    assert!(stage_dir(root, "../x").is_err());
    assert!(stage_dir(root, "").is_err());
}

#[test]
fn orphans_are_removed() {
    let dir = temp("orphans");
    fs::create_dir_all(dir.join("root/keep")).unwrap();
    fs::create_dir_all(dir.join("root/gone")).unwrap();
    assert_eq!(remove_orphans(&dir.join("root"), &["keep".into()]), 1);
    assert!(dir.join("root/keep").exists());
}

#[test]
fn history_checkpoints_jump_and_survive_a_bundle() {
    if !history::available() {
        return;
    }
    let dir = temp("history");
    let stage = dir.join("stage");
    let repo = stage.join("repo");
    fs::write(stage.join("assets/s.png"), b"img").unwrap();
    let img = || vec![PayloadAsset { staged_name: "s.png".into(), export_name: "01-s.png".into() }];

    assert!(history::checkpoint(&repo, &stage, &payload("one", img()), "first").unwrap());
    assert!(!history::checkpoint(&repo, &stage, &payload("one", img()), "same").unwrap());
    assert!(history::checkpoint(&repo, &stage, &payload("two", vec![]), "second").unwrap());
    let status = history::status(&repo);
    assert_eq!(status.total, 2);
    assert_eq!(status.commits[0].message, "second");
    let first = status.undo.clone().unwrap();

    let back = history::jump(&repo, &stage, &first).unwrap();
    assert_eq!(back.markdown, "one\n");
    assert_eq!(back.assets.len(), 1);
    assert_eq!(fs::read(stage.join("assets").join(&back.assets[0].staged_name)).unwrap(), b"img");
    let status = history::status(&repo);
    assert!(status.undo.is_none());
    assert_eq!(status.redo.as_deref(), Some(status.commits[0].hash.as_str()));

    let bundle = dir.join("h.bundle");
    assert!(history::export(&repo, &bundle).unwrap());
    let restored = dir.join("restored");
    history::restore(&restored, &bundle).unwrap();
    let status = history::status(&restored);
    assert_eq!(status.total, 2);
    assert!(status.redo.is_some());

    assert!(history::checkpoint(&repo, &stage, &payload("three", vec![]), "branch").unwrap());
    let status = history::status(&repo);
    assert!(status.redo.is_none());
    assert_eq!(status.total, 2);
}

#[test]
fn tree_blob_bytes_sums_only_numeric_blob_sizes() {
    let listing = "100644 blob abc 12\tnote.md\n100644 blob def 345\tdoc.json\n040000 tree 000 -\tassets\n";
    assert_eq!(history::tree_blob_bytes(listing), 357);
}

#[test]
fn history_restore_and_load_enforce_space_and_memory_limits() {
    if !history::available() {
        return;
    }
    let dir = temp("history-limits");
    let stage = dir.join("stage");
    let repo = stage.join("repo");
    history::checkpoint(&repo, &stage, &payload("uno", vec![]), "first").unwrap();
    let bundle = dir.join("h.bundle");
    assert!(history::export(&repo, &bundle).unwrap());

    let restored = dir.join("restored");
    let err = history::restore_with_limits(
        &restored,
        &bundle,
        |path| {
            assert_eq!(path, restored.as_path());
            Ok((1_000_000_000, 1))
        },
        |_| Ok((1_000_000_000, 1_000_000_000)),
    )
    .unwrap_err();
    assert!(err.contains("espacio"), "{err}");
    assert!(!restored.join("doc.json").exists());

    let restored_zero = dir.join("restored-zero");
    history::restore_with_limits(
        &restored_zero,
        &bundle,
        |_| Ok((1_000_000_000_000, 1_000_000_000_000)),
        |_| Ok((0, 0)),
    )
    .unwrap();
    assert!(restored_zero.join("doc.json").is_file());

    let refused = dir.join("load-refused");
    let err = history::load_with_memory(&repo, &refused, || Ok((10 * 1024 * 1024 * 1024, 1))).unwrap_err();
    assert!(err.contains("memoria"), "{err}");
    assert!(!refused.join("assets").exists());

    let contents = history::load_with_memory(&repo, &dir.join("load-ok"), || Ok((10 * 1024 * 1024 * 1024, 5 * 1024 * 1024 * 1024))).unwrap();
    assert_eq!(contents.markdown, "uno\n");
}

fn run_git_stdin(dir: &std::path::Path, args: &[&str], input: &str) -> String {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_bundle_repo(build: &std::path::Path, name: &str) {
    fs::create_dir_all(build).unwrap();
    run_git_stdin(build, &["init", "-q", "-b", "main"], "");
    run_git_stdin(build, &["config", "user.name", "test"], "");
    run_git_stdin(build, &["config", "user.email", "test@example.com"], "");
    let _ = name;
}

fn write_bundle(dir: &std::path::Path, build: &std::path::Path, top: &str, bundle_name: &str) -> PathBuf {
    let commit = run_git_stdin(build, &["commit-tree", top, "-m", "history"], "");
    run_git_stdin(build, &["update-ref", "refs/heads/main", &commit], "");
    let bundle = dir.join(bundle_name);
    run_git_stdin(build, &["bundle", "create", "-q", bundle.to_str().unwrap(), "main"], "");
    bundle
}

fn valid_note_tree(build: &std::path::Path, prefix: &str) -> String {
    let note = run_git_stdin(build, &["hash-object", "-w", "--stdin"], &format!("{prefix}note\n"));
    let doc = run_git_stdin(build, &["hash-object", "-w", "--stdin"], r#"{"version":3,"blocks":[]}"#);
    let meta = run_git_stdin(build, &["hash-object", "-w", "--stdin"], r#"{"version":3,"title":"T"}"#);
    format!("100644 blob {note}\tnote.md\n100644 blob {doc}\tdoc.json\n100644 blob {meta}\tmeta.json\n")
}

fn assets_fanout_bundle(dir: &std::path::Path, entries: usize) -> PathBuf {
    let build = dir.join("assets-build");
    init_bundle_repo(&build, "assets");
    let blob = run_git_stdin(&build, &["hash-object", "-w", "--stdin"], "");
    let mut asset_lines = String::new();
    for i in 0..entries {
        asset_lines.push_str(&format!("100644 blob {blob}\t{i:04}.bin\n"));
    }
    let assets = run_git_stdin(&build, &["mktree"], &asset_lines);
    let mut top_lines = valid_note_tree(&build, "uno");
    top_lines.push_str(&format!("040000 tree {assets}\tassets\n"));
    let top = run_git_stdin(&build, &["mktree"], &top_lines);
    write_bundle(dir, &build, &top, "assets-fanout.bundle")
}

fn nested_chain_bundle(dir: &std::path::Path) -> PathBuf {
    let build = dir.join("chain-build");
    init_bundle_repo(&build, "chain");
    let blob = run_git_stdin(&build, &["hash-object", "-w", "--stdin"], "x");
    let mut tree = run_git_stdin(&build, &["mktree"], &format!("100644 blob {blob}\tfile\n"));
    for _ in 0..300 {
        tree = run_git_stdin(&build, &["mktree"], &format!("040000 tree {tree}\ta\n"));
    }
    let mut top = String::new();
    for i in 0..200 {
        top.push_str(&format!("040000 tree {tree}\t{i:04}\n"));
    }
    let top = run_git_stdin(&build, &["mktree"], &top);
    write_bundle(dir, &build, &top, "chain.bundle")
}

#[test]
fn history_jump_checks_before_resetting_main_and_keeps_stage_untouched() {
    if !history::available() {
        return;
    }
    let dir = temp("jump-limits");
    let stage = dir.join("stage");
    let repo = stage.join("repo");
    history::checkpoint(&repo, &stage, &payload("uno", vec![]), "first").unwrap();
    history::checkpoint(&repo, &stage, &payload("dos", vec![]), "second").unwrap();
    let status = history::status(&repo);
    let first = status.undo.clone().unwrap();
    let main_before = run_git_stdin(&repo, &["rev-parse", "main"], "");
    let tip_before = run_git_stdin(&repo, &["rev-parse", "refs/capy/tip"], "");
    let jump_stage = dir.join("jump-stage");
    fs::create_dir_all(&jump_stage).unwrap();
    fs::write(jump_stage.join("sentinel"), b"x").unwrap();

    let err = history::jump_with_limits(
        &repo,
        &jump_stage,
        &first,
        |_| Ok((1_000_000_000_000, 1_000_000_000_000)),
        |_| Ok((0, 0)),
        || Ok((10 * 1024 * 1024 * 1024, 1)),
    )
    .unwrap_err();
    assert!(err.contains("memoria"), "{err}");
    assert_eq!(run_git_stdin(&repo, &["rev-parse", "main"], ""), main_before);
    assert_eq!(run_git_stdin(&repo, &["rev-parse", "refs/capy/tip"], ""), tip_before);
    assert!(!jump_stage.join("assets").exists());
    assert_eq!(fs::read(jump_stage.join("sentinel")).unwrap(), b"x");

    let err = history::jump_with_limits(
        &repo,
        &jump_stage,
        &first,
        |_| Ok((1_000_000_000, 1)),
        |_| Ok((0, 0)),
        || Ok((10 * 1024 * 1024 * 1024, 5 * 1024 * 1024 * 1024)),
    )
    .unwrap_err();
    assert!(err.contains("espacio"), "{err}");
    assert_eq!(run_git_stdin(&repo, &["rev-parse", "main"], ""), main_before);
    assert_eq!(run_git_stdin(&repo, &["rev-parse", "refs/capy/tip"], ""), tip_before);
    assert!(!jump_stage.join("assets").exists());
    assert_eq!(fs::read(jump_stage.join("sentinel")).unwrap(), b"x");
}

#[test]
fn history_restore_refuses_asset_fanout_without_buffering() {
    if !history::available() {
        return;
    }
    let dir = temp("fanout-space");
    let bundle = assets_fanout_bundle(&dir, 1000);
    let restored = dir.join("restored");
    let started = std::time::Instant::now();
    let err = history::restore_with_limits(
        &restored,
        &bundle,
        |_| Ok((1_000_000_000, 50_100_000)),
        |_| Ok((1_000_000_000_000, 1_000_000_000_000)),
    )
    .unwrap_err();
    assert!(err.contains("espacio"), "{err}");
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(!restored.join("doc.json").exists());
}

#[test]
fn history_restore_refuses_fanout_by_inode_limit() {
    if !history::available() {
        return;
    }
    let dir = temp("fanout-inodes");
    let bundle = assets_fanout_bundle(&dir, 1000);
    let restored = dir.join("restored");
    let err = history::restore_with_limits(
        &restored,
        &bundle,
        |_| Ok((1_000_000_000_000, 1_000_000_000_000)),
        |_| Ok((1_000_000_000, 10_000_500)),
    )
    .unwrap_err();
    assert!(err.contains("inodos"), "{err}");
    assert!(!restored.join("doc.json").exists());
}

#[test]
fn history_restore_rejects_nested_chain_shape_quickly_without_checkout() {
    if !history::available() {
        return;
    }
    let dir = temp("shape-chain");
    let bundle = nested_chain_bundle(&dir);
    let restored = dir.join("restored");
    let started = std::time::Instant::now();
    let err = history::restore_with_limits(
        &restored,
        &bundle,
        |_| Ok((1_000_000_000_000, 1_000_000_000_000)),
        |_| Ok((0, 0)),
    )
    .unwrap_err();
    assert!(err.contains("historial"), "{err}");
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(!restored.join("0000").exists());
    assert!(!restored.join("a").exists());
    assert!(restored.read_dir().unwrap().all(|entry| entry.unwrap().file_name() == ".git"));
}

#[test]
fn history_restore_rejects_in_tree_gitattributes_and_keeps_blob_sizes() {
    if !history::available() {
        return;
    }
    let dir = temp("shape-attributes");
    let malicious = dir.join("malicious-build");
    init_bundle_repo(&malicious, "malicious");
    let attr = run_git_stdin(&malicious, &["hash-object", "-w", "--stdin"], "* ident\n");
    let mut top_lines = valid_note_tree(&malicious, "uno");
    top_lines.push_str(&format!("100644 blob {attr}\t.gitattributes\n"));
    let top = run_git_stdin(&malicious, &["mktree"], &top_lines);
    let bad_bundle = write_bundle(&dir, &malicious, &top, "bad-attributes.bundle");
    let rejected = dir.join("rejected");
    let err = history::restore_with_limits(
        &rejected,
        &bad_bundle,
        |_| Ok((1_000_000_000_000, 1_000_000_000_000)),
        |_| Ok((0, 0)),
    )
    .unwrap_err();
    assert!(err.contains("historial"), "{err}");
    assert!(!rejected.join(".gitattributes").exists());
    assert!(!rejected.join("note.md").exists());

    let valid = dir.join("valid-build");
    init_bundle_repo(&valid, "valid");
    let note_text = "$Id$\n".repeat(1000);
    let asset_text = "$Id$\n".repeat(500);
    let note = run_git_stdin(&valid, &["hash-object", "-w", "--stdin"], &note_text);
    let doc = run_git_stdin(&valid, &["hash-object", "-w", "--stdin"], r#"{"version":3,"blocks":[]}"#);
    let meta = run_git_stdin(&valid, &["hash-object", "-w", "--stdin"], r#"{"version":3,"title":"T"}"#);
    let asset = run_git_stdin(&valid, &["hash-object", "-w", "--stdin"], &asset_text);
    let assets = run_git_stdin(&valid, &["mktree"], &format!("100644 blob {asset}\t01-file.bin\n"));
    let top_lines = format!(
        "100644 blob {note}\tnote.md\n100644 blob {doc}\tdoc.json\n100644 blob {meta}\tmeta.json\n040000 tree {assets}\tassets\n"
    );
    let top = run_git_stdin(&valid, &["mktree"], &top_lines);
    let good_bundle = write_bundle(&dir, &valid, &top, "good-attributes.bundle");
    let restored = dir.join("restored-ok");
    history::restore_with_limits(
        &restored,
        &good_bundle,
        |_| Ok((1_000_000_000_000, 1_000_000_000_000)),
        |_| Ok((0, 0)),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(restored.join("note.md")).unwrap(), note_text);
    assert_eq!(fs::read_to_string(restored.join("assets/01-file.bin")).unwrap(), asset_text);
    let attributes = fs::read_to_string(restored.join(".git/info/attributes")).unwrap();
    assert_eq!(attributes, "* -text -ident -filter -diff -working-tree-encoding -eol\n");
    let attributes_file = run_git_stdin(&restored, &["config", "core.attributesFile"], "");
    assert!(PathBuf::from(&attributes_file).starts_with(restored.join(".git")));
    assert_eq!(fs::metadata(&attributes_file).unwrap().len(), 0);
}

#[test]
fn history_accepts_executable_asset_and_stages_0644() {
    if !history::available() {
        return;
    }
    let dir = temp("history-exec-stage");
    let stage = dir.join("stage");
    let repo = stage.join("repo");
    let staged = stage.join("assets/s.png");
    fs::write(&staged, b"img").unwrap();
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)).unwrap();
    let payload = payload("uno", vec![PayloadAsset { staged_name: "s.png".into(), export_name: "01-s.png".into() }]);
    history::checkpoint(&repo, &stage, &payload, "first").unwrap();
    let listing = run_git_stdin(&repo, &["ls-tree", "-r", "main"], "");
    assert!(listing.contains("100644 blob"), "{listing}");
    assert!(!listing.contains("100755"), "{listing}");
    let bundle = dir.join("h.bundle");
    assert!(history::export(&repo, &bundle).unwrap());
    let restored = dir.join("restored");
    history::restore_with_limits(
        &restored,
        &bundle,
        |_| Ok((1_000_000_000_000, 1_000_000_000_000)),
        |_| Ok((0, 0)),
    )
    .unwrap();
    let load_stage = dir.join("loaded");
    let contents = history::load_with_memory(&restored, &load_stage, || Ok((10 * 1024 * 1024 * 1024, 5 * 1024 * 1024 * 1024))).unwrap();
    assert_eq!(contents.assets.len(), 1);
    let mode = fs::metadata(load_stage.join("assets").join(&contents.assets[0].staged_name)).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644, "{mode:o}");
}

#[test]
fn history_restore_accepts_executable_blobs_in_bundle() {
    if !history::available() {
        return;
    }
    let dir = temp("history-exec-bundle");
    let build = dir.join("build-exec");
    init_bundle_repo(&build, "exec");
    fs::create_dir_all(build.join("assets")).unwrap();
    fs::write(build.join("note.md"), b"uno\n").unwrap();
    fs::write(build.join("doc.json"), br#"{"version":3,"blocks":[]}"#).unwrap();
    fs::write(build.join("meta.json"), br#"{"version":3,"title":"T"}"#).unwrap();
    fs::write(build.join("assets/01-file.bin"), b"exec-asset").unwrap();
    run_git_stdin(&build, &["add", "-A"], "");
    run_git_stdin(&build, &["update-index", "--chmod=+x", "note.md", "assets/01-file.bin"], "");
    run_git_stdin(&build, &["commit", "-q", "-m", "exec"], "");
    let listing = run_git_stdin(&build, &["ls-tree", "-r", "HEAD"], "");
    assert!(listing.contains("100755"), "{listing}");
    run_git_stdin(&build, &["update-ref", "refs/capy/tip", "main"], "");
    let bundle = dir.join("exec.bundle");
    run_git_stdin(&build, &["bundle", "create", "-q", bundle.to_str().unwrap(), "--all"], "");
    let restored = dir.join("restored");
    history::restore_with_limits(
        &restored,
        &bundle,
        |_| Ok((1_000_000_000_000, 1_000_000_000_000)),
        |_| Ok((0, 0)),
    )
    .unwrap();
    assert_eq!(fs::read(restored.join("assets/01-file.bin")).unwrap(), b"exec-asset");
    let load_stage = dir.join("loaded");
    let contents = history::load_with_memory(&restored, &load_stage, || Ok((10 * 1024 * 1024 * 1024, 5 * 1024 * 1024 * 1024))).unwrap();
    let mode = fs::metadata(load_stage.join("assets").join(&contents.assets[0].staged_name)).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644, "{mode:o}");
}

#[test]
fn history_load_does_not_follow_symlinked_doc_json() {
    if !history::available() {
        return;
    }
    let dir = temp("history-symlink-doc");
    let stage = dir.join("stage");
    let repo = stage.join("repo");
    history::checkpoint(&repo, &stage, &payload("uno", vec![]), "first").unwrap();
    fs::remove_file(repo.join("doc.json")).unwrap();
    std::os::unix::fs::symlink("/dev/zero", repo.join("doc.json")).unwrap();
    let started = std::time::Instant::now();
    let contents = history::load_with_memory(&repo, &dir.join("load-ok"), || Ok((10 * 1024 * 1024 * 1024, 5 * 1024 * 1024 * 1024))).unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert!(contents.doc_json.is_none());
    assert_eq!(contents.markdown, "uno\n");
}

#[test]
fn history_load_skips_symlinked_assets() {
    if !history::available() {
        return;
    }
    let dir = temp("history-symlink-asset");
    let stage = dir.join("stage");
    let repo = stage.join("repo");
    history::checkpoint(&repo, &stage, &payload("uno", vec![]), "first").unwrap();
    let secret_dir = dir.join("secret");
    fs::create_dir_all(&secret_dir).unwrap();
    fs::write(secret_dir.join("key.txt"), b"secret").unwrap();
    std::os::unix::fs::symlink(&secret_dir, repo.join("assets/evil")).unwrap();
    let out = dir.join("load-ok");
    let contents = history::load_with_memory(&repo, &out, || Ok((10 * 1024 * 1024 * 1024, 5 * 1024 * 1024 * 1024))).unwrap();
    assert!(contents.assets.is_empty());
    assert!(!out.join("assets").read_dir().unwrap().any(|e| {
        let name = e.unwrap().file_name().into_string().unwrap();
        name.contains("evil") || name == "key.txt"
    }));
}

#[test]
fn history_keeps_only_the_newest_checkpoints() {
    if !history::available() {
        return;
    }
    let dir = temp("trim");
    let stage = dir.join("stage");
    let repo = stage.join("repo");
    for i in 0..history::MAX_COMMITS + 3 {
        history::checkpoint(&repo, &stage, &payload(&format!("v{i}"), vec![]), &format!("edit {i}")).unwrap();
    }
    let status = history::status(&repo);
    assert_eq!(status.total, history::MAX_COMMITS);
    assert_eq!(status.commits[0].message, format!("edit {}", history::MAX_COMMITS + 2));
    assert_eq!(fs::read_to_string(repo.join("note.md")).unwrap(), format!("v{}\n", history::MAX_COMMITS + 2));
}

fn note_zip_with_assets(dir: &std::path::Path, count: usize) -> PathBuf {
    let target = dir.join(format!("many-{count}.capynote"));
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("meta.json", opts).unwrap();
    zip.write_all(br#"{"version":4,"title":"Many"}"#).unwrap();
    for i in 0..count {
        zip.start_file(format!("assets/{:02}-f{}.bin", i + 1, i), opts).unwrap();
        zip.write_all(format!("file-{i}").as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    target
}

#[test]
fn unpack_stages_chips_and_their_associated_files() {
    let dir = temp("associated");
    let target = note_zip_with_assets(&dir, 25);
    let contents = archive::unpack(&target, &dir.join("out")).unwrap();
    assert_eq!(contents.assets.len(), 25);
    assert_eq!(fs::read_dir(dir.join("out/assets")).unwrap().count(), 25);
}

fn zip_with_big_asset_and_files(dir: &std::path::Path, count: usize) -> PathBuf {
    let target = dir.join(format!("big-{count}.capynote"));
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("meta.json", opts).unwrap();
    zip.write_all(br#"{"version":4,"title":"Big"}"#).unwrap();
    let chips: Vec<serde_json::Value> = (0..25)
        .map(|i| json!({ "type": "chip", "id": format!("c{i}"), "archivePath": format!("assets/{:03}-x.png", i + 1), "assetName": "x.png", "sizeBytes": 1 }))
        .collect();
    let doc = json!({ "version": 4, "title": "Big", "blocks": [{ "id": "b1", "type": "paragraph", "children": chips }] });
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(doc.to_string().as_bytes()).unwrap();
    zip.start_file("assets/01-big.mp4", opts).unwrap();
    let chunk = vec![0u8; 1024 * 1024];
    for _ in 0..60 {
        zip.write_all(&chunk).unwrap();
    }
    for i in 1..count {
        zip.start_file(format!("assets/{:03}-f{}.bin", i + 1, i), opts).unwrap();
        zip.write_all(format!("file-{i}").as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    target
}

#[test]
fn unpack_stages_a_sixty_megabyte_asset_and_one_hundred_files() {
    let dir = temp("big-many");
    let target = zip_with_big_asset_and_files(&dir, 100);
    let out = dir.join("out");
    let contents = archive::unpack(&target, &out).unwrap();
    assert_eq!(contents.assets.len(), 100);
    assert_eq!(contents.assets[0].archive_path, "assets/01-big.mp4");
    assert_eq!(fs::metadata(out.join("assets").join(&contents.assets[0].staged_name)).unwrap().len(), 60 * 1024 * 1024);
    assert_eq!(fs::read_dir(out.join("assets")).unwrap().count(), 100);
}

#[test]
fn inspect_warns_about_big_assets_and_many_files() {
    let dir = temp("inspect-warnings");
    let target = zip_with_big_asset_and_files(&dir, 100);
    let info = archive::inspect(&target).unwrap();
    assert!(info.entries >= 100);
    assert!(info.compressed_bytes >= 60 * 1024 * 1024);
    assert!(info.uncompressed_bytes >= 60 * 1024 * 1024);
    assert_eq!(info.largest.name, "assets/01-big.mp4");
    assert!(info.ratio >= 1.0);
    assert!(info.warnings.iter().any(|w| w.contains("adjunto")), "{:?}", info.warnings);
    assert!(info.warnings.iter().any(|w| w.contains("01-big.mp4")), "{:?}", info.warnings);
}

#[test]
fn inspect_accepts_a_zero_byte_file_as_empty() {
    let dir = temp("inspect-empty");
    let target = dir.join("empty.capynote");
    fs::write(&target, b"").unwrap();
    assert_eq!(archive::inspect(&target).unwrap(), archive::Inspection::default());
    assert_eq!(archive::inspect_bytes(b"").unwrap(), archive::Inspection::default());
}

#[test]
fn inspect_does_not_count_associated_files_as_attachments() {
    let dir = temp("inspect-associated");
    let target = dir.join("associated.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let doc = json!({
        "version": 3,
        "title": "One chip",
        "blocks": [{ "id": "b1", "type": "paragraph", "children": [
            { "type": "chip", "id": "c1", "archivePath": "assets/01-a.png", "assetName": "a.png", "sizeBytes": 1,
              "files": [{ "archivePath": "assets/01-data.json", "assetName": "data.json" }] }
        ] }]
    });
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(doc.to_string().as_bytes()).unwrap();
    zip.start_file("assets/01-a.png", opts).unwrap();
    zip.write_all(b"img").unwrap();
    for i in 0..30 {
        zip.start_file(format!("assets/{:02}-f{}.bin", i + 2, i), opts).unwrap();
        zip.write_all(b"x").unwrap();
    }
    zip.finish().unwrap();
    let info = archive::inspect(&target).unwrap();
    assert!(!info.warnings.iter().any(|w| w.contains("adjunto")), "{:?}", info.warnings);
}

#[test]
fn unpack_rejects_an_entry_that_lies_about_its_declared_size() {
    let dir = temp("lying-header");
    let target = dir.join("lying.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("assets/01-evil.png", opts).unwrap();
    zip.write_all(b"0123456789").unwrap();
    zip.finish().unwrap();

    let mut bytes = fs::read(&target).unwrap();
    for i in 0..bytes.len().saturating_sub(4) {
        if bytes[i..i + 4] == [0x50, 0x4b, 0x03, 0x04] {
            bytes[i + 22..i + 26].copy_from_slice(&4u32.to_le_bytes());
        }
        if bytes[i..i + 4] == [0x50, 0x4b, 0x01, 0x02] {
            bytes[i + 24..i + 28].copy_from_slice(&4u32.to_le_bytes());
        }
    }
    fs::write(&target, bytes).unwrap();

    let err = archive::unpack(&target, &dir.join("out")).unwrap_err();
    assert!(err.contains("declarado") || err.contains("tamaño"), "{err}");
}

#[test]
fn free_space_check_refuses_when_needed_does_not_fit() {
    let dir = temp("free-space");
    let err = archive::ensure_free_space_with(&dir, 100 * 1024 * 1024, |_| Ok((1024 * 1024 * 1024, 50 * 1024 * 1024))).unwrap_err();
    assert!(err.contains("espacio"), "{err}");
    assert!(archive::ensure_free_space_with(&dir, 1024, |_| Ok((10 * 1024 * 1024 * 1024, 5 * 1024 * 1024 * 1024))).is_ok());
}

#[test]
fn inode_check_skips_dynamic_inode_filesystems_and_enforces_normal_ones() {
    assert!(archive::check_free_inodes_against(0, 0, 1_000_000).is_ok());
    let total = 1_000_000_000u64;
    let margin = archive::free_inodes_margin(total);
    assert!(archive::check_free_inodes_against(total, margin + 100, 100).is_ok());
    assert!(archive::check_free_inodes_against(total, margin + 99, 100).is_err());
    let dir = temp("inode-injected");
    assert!(archive::ensure_free_inodes_with(&dir, 1_000_000, |_| Ok((0, 0))).is_ok());
    assert!(archive::ensure_free_inodes_with(&dir, 100, |_| Ok((total, margin + 99))).is_err());
}

#[test]
fn real_statvfs_helpers_return_plausible_values() {
    let dir = temp("statvfs");
    let (total, available) = archive::filesystem_space(&dir).unwrap();
    assert!(total > 0);
    assert!(available <= total);
    let (inode_total, inode_available) = archive::filesystem_inodes(&dir).unwrap();
    if inode_total == 0 {
        assert_eq!(inode_available, 0);
    } else {
        assert!(inode_available > 0);
        assert!(inode_available <= inode_total);
    }
}

#[test]
fn memory_check_refuses_when_needed_does_not_fit() {
    let gib = 1024 * 1024 * 1024;
    let total = 10 * gib;
    let available = 5 * gib;
    let margin = gib;
    let needed = available - margin + 1;
    let err = archive::ensure_free_memory_with(needed, || Ok((total, available))).unwrap_err();
    assert!(err.contains("memoria"), "{err}");
    assert!(err.contains("MB"), "{err}");
    assert!(archive::ensure_free_memory_with(available - margin, || Ok((total, available))).is_ok());
}

#[test]
fn pack_refuses_notes_from_a_newer_version() {
    let dir = temp("future-version");
    let stage = dir.join("stage");
    let target = dir.join("future.capynote");

    let mut newer_doc = payload("futuro", vec![]);
    newer_doc.doc_json = json!({ "version": 5, "title": "Test", "blocks": [] }).to_string();
    let err = archive::pack(&target, &stage, &newer_doc, None).unwrap_err();
    assert!(err.contains("versión"), "{err}");
    assert!(!target.exists());

    let mut newer_meta = payload("futuro", vec![]);
    newer_meta.meta = r#"{"version":5}"#.into();
    let err = archive::pack(&target, &stage, &newer_meta, None).unwrap_err();
    assert!(err.contains("versión"), "{err}");
    assert!(!target.exists());
}

#[test]
fn merged_meta_preserves_unknown_fields() {
    let meta = archive::merged_meta(r#"{"version": 4, "future": { "nested": [1, 2] }, "custom": "x"}"#, "T", 7).unwrap();
    let expected = serde_json::to_string_pretty(&json!({ "version": 4, "future": { "nested": [1, 2] }, "custom": "x", "title": "T", "updatedAt": 7, "app": "capy" })).unwrap();
    assert_eq!(meta, expected);
    let parsed: serde_json::Value = serde_json::from_str(&meta).unwrap();
    assert_eq!(parsed["version"], 4);
    assert_eq!(parsed["future"], json!({ "nested": [1, 2] }));
    assert_eq!(parsed["custom"], "x");
    assert_eq!(parsed["title"], "T");
    assert_eq!(parsed["updatedAt"], 7);
    assert_eq!(parsed["app"], "capy");
}

fn write_versioned_zip(path: &std::path::Path, doc: serde_json::Value, meta: serde_json::Value) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("meta.json", opts).unwrap();
    zip.write_all(meta.to_string().as_bytes()).unwrap();
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(doc.to_string().as_bytes()).unwrap();
    zip.finish().unwrap();
}

fn payload_with_assets(assets: Vec<PayloadAsset>) -> Payload {
    payload("x", assets)
}

#[test]
fn pack_and_checkpoint_accept_many_assets_and_copy_identical_duplicates_once() {
    let dir = temp("many-assets");
    let stage = dir.join("stage");
    let mut assets = Vec::new();
    for i in 0..100 {
        let staged = format!("s{i}.bin");
        fs::write(stage.join("assets").join(&staged), format!("file-{i}")).unwrap();
        assets.push(PayloadAsset { staged_name: staged, export_name: format!("{i:03}-e{i}.bin") });
    }
    assets.push(PayloadAsset { staged_name: "s0.bin".into(), export_name: "000-e0.bin".into() });
    let p = payload_with_assets(assets);
    let target = dir.join("many.capynote");
    archive::pack(&target, &stage, &p, None).unwrap();
    let contents = archive::unpack(&target, &dir.join("out")).unwrap();
    assert_eq!(contents.assets.len(), 100);

    if history::available() {
        let repo = stage.join("repo");
        assert!(history::checkpoint(&repo, &stage, &p, "many").unwrap());
        assert_eq!(fs::read_dir(repo.join("assets")).unwrap().count(), 100);
    }
}

#[test]
fn pack_rejects_duplicate_staged_name_with_a_different_export_name() {
    let dir = temp("duplicate-different-export");
    let stage = dir.join("stage");
    fs::write(stage.join("assets/a.png"), b"x").unwrap();
    let p = payload_with_assets(vec![
        PayloadAsset { staged_name: "a.png".into(), export_name: "01-a.png".into() },
        PayloadAsset { staged_name: "a.png".into(), export_name: "02-a.png".into() },
    ]);
    let target = dir.join("duplicate.capynote");
    let err = archive::pack(&target, &stage, &p, None).unwrap_err();
    assert!(err.contains("repetido"), "{err}");
    assert!(!target.exists());
}

#[test]
fn history_checkpoint_refuses_future_source_versions() {
    let dir = temp("history-future-source");
    let stage = dir.join("stage");
    archive::write_source_version(&stage, 5).unwrap();
    let err = history::checkpoint(&stage.join("repo"), &stage, &payload_with_assets(vec![]), "x").unwrap_err();
    assert!(err.contains("versión"), "{err}");
}

#[test]
fn version_parsing_matches_capynote_rules() {
    assert_eq!(archive::version_of(&json!({})), 3);
    assert_eq!(archive::version_of(&json!({ "version": 4 })), 4);
    assert_eq!(archive::version_of(&json!({ "version": 5 })), 5);
    for invalid in [json!({ "version": 4.5 }), json!({ "version": "v5" }), json!({ "version": "4" }), json!({ "version": -1 }), json!({ "version": null })] {
        assert!(archive::version_of(&invalid) > archive::MAX_DOC_VERSION, "{invalid}");
    }

    let mut p = payload_with_assets(vec![]);
    assert!(archive::ensure_writable(&p).is_ok());
    p.meta = r#"{"version": 4.5}"#.into();
    assert!(archive::ensure_writable(&p).is_err());
    p.meta = "{}".into();
    p.doc_json = json!({ "version": "v5", "blocks": [] }).to_string();
    assert!(archive::ensure_writable(&p).is_err());
    p.doc_json = json!({ "blocks": [] }).to_string();
    assert!(archive::ensure_writable(&p).is_ok());
}

#[test]
fn unpack_reports_source_version_from_doc_json_and_meta_json() {
    let dir = temp("source-version");
    let target = dir.join("future.capynote");
    write_versioned_zip(&target, json!({ "version": 5, "blocks": [] }), json!({ "version": 4, "title": "F" }));
    let contents = archive::unpack(&target, &dir.join("out")).unwrap();
    assert_eq!(contents.source_version, 5);

    let invalid = dir.join("invalid.capynote");
    write_versioned_zip(&invalid, json!({ "version": 4.5, "blocks": [] }), json!({ "version": 4 }));
    let contents = archive::unpack(&invalid, &dir.join("out2")).unwrap();
    assert!(contents.source_version > archive::MAX_DOC_VERSION);

    let corrupt = dir.join("corrupt.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&corrupt).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("meta.json", opts).unwrap();
    zip.write_all(br#"{"version":4}"#).unwrap();
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(b"not json").unwrap();
    zip.finish().unwrap();
    assert!(archive::source_version(&corrupt) > archive::MAX_DOC_VERSION);
    assert!(archive::source_version_from_bytes(&fs::read(&corrupt).unwrap()) > archive::MAX_DOC_VERSION);
    let contents = archive::unpack(&corrupt, &dir.join("out3")).unwrap();
    assert!(contents.source_version > archive::MAX_DOC_VERSION);
}

fn patch_zip_entry_sizes(path: &std::path::Path, entry_name: &str, size: u32) {
    let mut bytes = fs::read(path).unwrap();
    let target = entry_name.as_bytes();
    for i in 0..bytes.len().saturating_sub(46) {
        if bytes[i..i + 4] == [0x50, 0x4b, 0x03, 0x04] {
            let name_len = u16::from_le_bytes([bytes[i + 26], bytes[i + 27]]) as usize;
            let start = i + 30;
            if start + name_len <= bytes.len() && &bytes[start..start + name_len] == target {
                bytes[i + 18..i + 22].copy_from_slice(&size.to_le_bytes());
                bytes[i + 22..i + 26].copy_from_slice(&size.to_le_bytes());
            }
        } else if bytes[i..i + 4] == [0x50, 0x4b, 0x01, 0x02] {
            let name_len = u16::from_le_bytes([bytes[i + 28], bytes[i + 29]]) as usize;
            let start = i + 46;
            if start + name_len <= bytes.len() && &bytes[start..start + name_len] == target {
                bytes[i + 20..i + 24].copy_from_slice(&size.to_le_bytes());
                bytes[i + 24..i + 28].copy_from_slice(&size.to_le_bytes());
            }
        }
    }
    fs::write(path, bytes).unwrap();
}

#[test]
fn inspect_skips_a_huge_doc_json_and_warns_instead_of_reading_it() {
    let dir = temp("huge-doc-json");
    let target = dir.join("huge.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("meta.json", opts).unwrap();
    zip.write_all(br#"{"version":3,"title":"Huge"}"#).unwrap();
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(br#"{"#).unwrap();
    zip.finish().unwrap();
    patch_zip_entry_sizes(&target, "doc.json", 400 * 1024 * 1024);

    let info = archive::inspect(&target).unwrap();
    assert!(info.uncompressed_bytes >= 400 * 1024 * 1024);
    assert!(info.warnings.iter().any(|w| w.contains("doc.json muy grande")), "{:?}", info.warnings);
    assert_eq!(archive::source_version(&target), archive::FORMAT_VERSION);
}

#[test]
fn inspect_counts_legacy_image_blocks_as_chips() {
    let dir = temp("inspect-image-blocks");
    let target = dir.join("images.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let blocks: Vec<serde_json::Value> = (0..21)
        .map(|i| json!({ "id": format!("b{i}"), "type": "image", "archivePath": "assets/01-a.png", "assetName": "a.png" }))
        .collect();
    let doc = json!({ "version": 3, "title": "Images", "blocks": blocks });
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(doc.to_string().as_bytes()).unwrap();
    zip.finish().unwrap();
    let info = archive::inspect(&target).unwrap();
    assert!(info.warnings.iter().any(|w| w.contains("21") && w.contains("adjunto")), "{:?}", info.warnings);
}

#[test]
fn unpack_refuses_a_nested_doc_that_passed_the_old_40x_memory_budget() {
    let dir = temp("memory-nested-bomb");
    let target = dir.join("nested.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("doc.json", opts).unwrap();
    let chain = format!("{}{}{}", "{\"\":".repeat(120), "{}", "}".repeat(120));
    let count = (8 * 1024 * 1024) / (chain.len() + 1);
    zip.write_all(b"[").unwrap();
    let mut declared = 1u64;
    for i in 0..count {
        if i > 0 {
            zip.write_all(b",").unwrap();
            declared += 1;
        }
        zip.write_all(chain.as_bytes()).unwrap();
        declared += chain.len() as u64;
    }
    zip.write_all(b"]").unwrap();
    declared += 1;
    zip.finish().unwrap();

    let mib = 1024 * 1024;
    let total = 10 * 1024 * mib;
    let margin = total / 10;
    let old_needed = declared * 40;
    let new_needed = declared * 45;
    let available = margin + old_needed + (new_needed - old_needed) / 2;
    assert!(archive::ensure_free_memory_with(old_needed, || Ok((total, available))).is_ok());
    assert!(archive::ensure_free_memory_with(new_needed, || Ok((total, available))).is_err());

    let out = dir.join("out");
    let err = archive::unpack_with_memory(&target, &out, || Ok((total, available))).unwrap_err();
    assert!(err.contains("memoria") && err.contains("MB"), "{err}");
    assert!(!out.exists());
}

#[test]
fn unpack_refuses_a_compressible_doc_that_passed_the_old_memory_estimate() {
    let dir = temp("memory-json-bomb");
    let target = dir.join("zeros.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(b"[").unwrap();
    let mut chunk = vec![0u8; 64 * 1024];
    for pair in chunk.chunks_exact_mut(2) {
        pair[0] = b'0';
        pair[1] = b',';
    }
    for _ in 0..128 {
        zip.write_all(&chunk).unwrap();
    }
    zip.write_all(b"0]").unwrap();
    zip.finish().unwrap();

    let mib = 1024 * 1024;
    let total = 10 * 1024 * mib;
    let available = 1100 * mib;
    let out = dir.join("out");
    let err = archive::unpack_with_memory(&target, &out, || Ok((total, available))).unwrap_err();
    assert!(err.contains("memoria") && err.contains("MB"), "{err}");
    assert!(!out.exists());
}

#[test]
fn inspect_warns_when_needed_memory_exceeds_half_available() {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("meta.json", opts).unwrap();
    zip.write_all(br#"{"version":3,"title":"Mem"}"#).unwrap();
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(br#"{"version":3,"blocks":[]}"#).unwrap();
    zip.start_file("note.md", opts).unwrap();
    zip.write_all(b"# Mem\n").unwrap();
    let bytes = zip.finish().unwrap().into_inner();

    let tight = archive::inspect_bytes_with_memory(&bytes, || Ok((10 * 1024 * 1024 * 1024, 100))).unwrap();
    assert!(tight.warnings.iter().any(|w| w.contains("memoria")), "{:?}", tight.warnings);
    let generous = archive::inspect_bytes_with_memory(&bytes, || Ok((10 * 1024 * 1024 * 1024, 10 * 1024 * 1024 * 1024))).unwrap();
    assert!(!generous.warnings.iter().any(|w| w.contains("memoria")), "{:?}", generous.warnings);
}

#[test]
fn scanner_counts_values_blocks_table_cells_and_chips() {
    let doc = r#"{"version":3,"title":"T","blocks":[{"id":"b1","type":"paragraph","children":[{"type":"chip","id":"c1"}]},{"id":"b2","type":"table","rows":[[[],[],[]],[[],[]]]}]}"#;
    let stats = archive::scan_json_bytes(doc.as_bytes(), "doc.json").unwrap();
    assert_eq!(stats.raw_bytes, doc.len() as u64);
    assert!(stats.string_bytes > 0);
    assert!(stats.values > 0);
    assert_eq!(stats.blocks, 2);
    assert_eq!(stats.table_cells, 5);
    assert_eq!(stats.chips, 1);
}

#[test]
fn newlines_in_strings_cost_a_line_box_each() {
    let raw = format!(r#"{{"version":3,"blocks":[{{"id":"b1","type":"paragraph","children":[{{"type":"text","text":"{}"}}]}}]}}"#, "\\n".repeat(500_000));
    let stats = archive::scan_json_bytes(raw.as_bytes(), "doc.json").unwrap();
    assert_eq!(stats.line_breaks, 500_000);
    let estimate = archive::estimated_doc_memory(&stats, 0);
    assert!(estimate >= 512 * 500_000, "{estimate}");
}

#[test]
fn structural_memory_estimate_scales_with_cells_arrays_and_objects() {
    let cells = 10_000usize;
    let row = format!("[{}]", vec!["[]"; cells].join(","));
    let doc = format!(r#"{{"version":3,"title":"T","blocks":[{{"id":"b1","type":"table","rows":[{row}]}}]}}"#);
    let stats = archive::scan_json_bytes(doc.as_bytes(), "doc.json").unwrap();
    assert_eq!(stats.table_cells, cells as u64);
    let estimate = archive::estimated_doc_memory(&stats, 0);
    assert!(estimate >= cells as u64 * archive::DOM_NODE_COST, "{estimate}");

    let arrays = format!("[{}]", vec!["[]"; 1000].join(","));
    let stats = archive::scan_json_bytes(arrays.as_bytes(), "doc.json").unwrap();
    let estimate = archive::estimated_json_memory(&stats);
    assert!(estimate >= 31 * arrays.len() as u64, "{estimate} vs {}", arrays.len());

    let mut objects = String::from("[");
    for i in 0..1000 {
        if i > 0 {
            objects.push(',');
        }
        objects.push_str(&format!(r#"{{"k{i}":0}}"#));
    }
    objects.push(']');
    let stats = archive::scan_json_bytes(objects.as_bytes(), "doc.json").unwrap();
    let estimate = archive::estimated_json_memory(&stats);
    assert!(estimate >= 31 * objects.len() as u64, "{estimate} vs {}", objects.len());

    let realistic = json!({
        "version": 3,
        "title": "Real",
        "blocks": [
            { "id": "b1", "type": "paragraph", "children": [{ "type": "text", "text": "hola mundo ".repeat(200) }] },
            { "id": "b2", "type": "table", "rows": [[[{ "type": "text", "text": "A" }], [{ "type": "text", "text": "B" }]]] },
            { "id": "b3", "type": "heading", "level": 2, "children": [{ "type": "text", "text": "Título" }] },
            { "id": "b4", "type": "bullet", "children": [{ "type": "text", "text": "elemento" }] }
        ]
    });
    let raw = realistic.to_string();
    let stats = archive::scan_json_bytes(raw.as_bytes(), "doc.json").unwrap();
    let estimate = archive::estimated_doc_memory(&stats, 0);
    assert!(estimate < 50 * raw.len() as u64, "{estimate} vs {}", raw.len());
}

#[test]
fn inspect_streams_a_large_doc_json_for_chips() {
    let dir = temp("inspect-large-doc");
    let target = dir.join("large-chips.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let chips: Vec<serde_json::Value> = (0..21)
        .map(|i| json!({ "type": "chip", "id": format!("c{i}"), "archivePath": "assets/01-a.png", "assetName": "a.png", "sizeBytes": 1 }))
        .collect();
    let doc_prefix = format!(
        r#"{{"version":3,"title":"Big","blocks":[{{"id":"b1","type":"paragraph","children":{}}}],"pad":""#,
        serde_json::Value::Array(chips)
    );
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(doc_prefix.as_bytes()).unwrap();
    let chunk = vec![b'x'; 1024 * 1024];
    for _ in 0..20 {
        zip.write_all(&chunk).unwrap();
    }
    zip.write_all(br#""}"#).unwrap();
    zip.finish().unwrap();

    let info = archive::inspect(&target).unwrap();
    assert!(info.uncompressed_bytes > 16 * 1024 * 1024);
    assert!(info.warnings.iter().any(|w| w.contains("21") && w.contains("adjunto")), "{:?}", info.warnings);
}

#[test]
fn source_version_treats_explicit_null_as_future() {
    let dir = temp("null-version");
    let target = dir.join("null.capynote");
    write_versioned_zip(&target, json!({ "version": null, "blocks": [] }), json!({ "version": 4 }));
    assert!(archive::source_version(&target) > archive::MAX_DOC_VERSION);
    let contents = archive::unpack(&target, &dir.join("out")).unwrap();
    assert!(contents.source_version > archive::MAX_DOC_VERSION);
}

#[test]
fn zero_byte_target_has_v3_and_can_be_saved() {
    let dir = temp("empty-target");
    let target = dir.join("empty.capynote");
    fs::write(&target, b"").unwrap();
    assert_eq!(archive::source_version(&target), archive::FORMAT_VERSION);
    assert_eq!(archive::source_version_from_bytes(&[]), archive::FORMAT_VERSION);
    archive::pack(&target, &dir.join("stage"), &payload("desde cero", vec![]), None).unwrap();
    let contents = archive::unpack(&target, &dir.join("out")).unwrap();
    assert_eq!(contents.markdown, "desde cero\n");
}

struct LazyDocReader<'a> {
    prefix: &'a [u8],
    byte: u8,
    remaining: u64,
    pos: usize,
}

impl<'a> LazyDocReader<'a> {
    fn new(prefix: &'a [u8], byte: u8, remaining: u64) -> Self {
        Self { prefix, byte, remaining, pos: 0 }
    }
}

impl Read for LazyDocReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos < self.prefix.len() {
            let count = buf.len().min(self.prefix.len() - self.pos);
            buf[..count].copy_from_slice(&self.prefix[self.pos..self.pos + count]);
            self.pos += count;
            return Ok(count);
        }
        if self.remaining == 0 {
            return Ok(0);
        }
        let count = (buf.len() as u64).min(self.remaining) as usize;
        buf[..count].fill(self.byte);
        self.remaining -= count as u64;
        Ok(count)
    }
}

#[test]
fn version_probe_is_bounded_on_lazily_generated_huge_doc_json() {
    let declared = 400 * 1024 * 1024;
    let mut huge_key = LazyDocReader::new(br#"{"#, b'a', declared - 2);
    let started = std::time::Instant::now();
    assert_eq!(archive::read_version_from(&mut huge_key, declared, "doc.json"), archive::VersionRead::Oversized);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));

    let mut version_early = LazyDocReader::new(br#"{"version":3,"pad":""#, b'x', declared - 22);
    assert_eq!(archive::read_version_from(&mut version_early, declared, "doc.json"), archive::VersionRead::Found(3));
}

#[test]
fn source_version_streams_a_large_doc_json_without_a_size_limit() {
    let dir = temp("large-doc-version");
    let target = dir.join("large.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("meta.json", opts).unwrap();
    zip.write_all(br#"{"version":3,"title":"Big"}"#).unwrap();
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(br#"{"version":3,"title":"Big","blocks":[],"pad":""#).unwrap();
    let chunk = vec![b'x'; 1024 * 1024];
    for _ in 0..20 {
        zip.write_all(&chunk).unwrap();
    }
    zip.write_all(br#""}"#).unwrap();
    zip.finish().unwrap();

    assert_eq!(archive::source_version(&target), 3);
    assert!(archive::check_version(archive::source_version(&target)).is_ok());
    let contents = archive::unpack(&target, &dir.join("out")).unwrap();
    assert_eq!(contents.source_version, 3);
}

#[test]
fn source_version_stops_at_version_before_reading_the_rest() {
    let dir = temp("version-stops-early");
    let target = dir.join("truncated.capynote");
    let mut zip = zip::ZipWriter::new(fs::File::create(&target).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("doc.json", opts).unwrap();
    zip.write_all(br#"{"version":3,"pad":""#).unwrap();
    let chunk = vec![b'x'; 1024 * 1024];
    for _ in 0..20 {
        zip.write_all(&chunk).unwrap();
    }
    zip.finish().unwrap();
    assert_eq!(archive::source_version(&target), 3);
}

#[test]
fn pack_refuses_to_overwrite_a_note_from_a_newer_version() {
    let dir = temp("overwrite-future");
    let target = dir.join("future.capynote");
    write_versioned_zip(&target, json!({ "version": 5, "blocks": [] }), json!({ "version": 4, "title": "F" }));
    let before = fs::read(&target).unwrap();
    let stage = dir.join("stage");

    let err = archive::pack(&target, &stage, &payload("x", vec![]), None).unwrap_err();
    assert!(err.contains("versión"), "{err}");
    assert_eq!(fs::read(&target).unwrap(), before);

    let invalid = dir.join("invalid.capynote");
    write_versioned_zip(&invalid, json!({ "version": 4.5, "blocks": [] }), json!({ "version": 4 }));
    let err = archive::pack(&invalid, &stage, &payload("x", vec![]), None).unwrap_err();
    assert!(err.contains("versión"), "{err}");
}

