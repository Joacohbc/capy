use crate::archive::{self, Payload, PayloadAsset};
use crate::{history, remove_orphans, stage_dir};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("capy-note-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("stage/assets")).unwrap();
    dir
}

fn payload(text: &str, assets: Vec<PayloadAsset>) -> Payload {
    let doc = json!({ "version": 3, "title": "Test", "blocks": [{ "id": "b1", "type": "paragraph", "children": [{ "type": "text", "text": text }] }] });
    Payload { markdown: format!("{text}\n"), doc_json: doc.to_string(), meta: json!({ "version": 3, "custom": 1 }), title: "Test".into(), assets }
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
    assert_eq!(contents.doc_json.unwrap()["blocks"][0]["children"][0]["text"], "hola");
    assert_eq!(contents.meta["custom"], 1);
    assert_eq!(contents.meta["app"], "capy");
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
    assert_eq!(contents.doc_json.unwrap()["blocks"][0]["type"], "paragraph");
    assert!(archive::create(&target, &dir).is_err());
}

#[test]
fn merged_meta_keeps_newer_versions() {
    let meta = archive::merged_meta(&json!({ "version": 4, "x": true }), " T ", 5);
    assert_eq!(meta, json!({ "version": 4, "x": true, "title": "T", "updatedAt": 5, "app": "capy" }));
}

#[test]
fn media_limits_depend_on_the_kind() {
    assert_eq!(archive::media_limit("a.PNG"), Some(archive::MAX_IMAGE_BYTES));
    assert_eq!(archive::media_limit("clip.mp4"), Some(archive::MAX_ASSET_BYTES));
    assert_eq!(archive::media_limit("voz.opus"), Some(archive::MAX_AUDIO_BYTES));
    assert_eq!(archive::media_limit("x.exe"), None);
    assert_eq!(archive::media_limit("noext"), None);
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

#[test]
fn herdr_bundles_map_their_tip() {
    if !history::available() {
        return;
    }
    let dir = temp("herdr");
    let stage = dir.join("stage");
    let repo = stage.join("repo");
    history::checkpoint(&repo, &stage, &payload("h", vec![]), "herdr").unwrap();
    let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(&repo).args(args).output().unwrap();
    git(&["update-ref", "refs/herdr/tip", "main"]);
    git(&["update-ref", "-d", "refs/capy/tip"]);
    let bundle = dir.join("herdr.bundle");
    git(&["bundle", "create", "-q", bundle.to_str().unwrap(), "main", "refs/herdr/tip"]);
    let restored = dir.join("restored");
    history::restore(&restored, &bundle).unwrap();
    assert_eq!(history::status(&restored).total, 1);
    let _: Value = json!(null);
}
