//! Golden compatibility: the fixtures generated from capy's v3/v4 output must still pack
//! byte-for-byte through the host layer backed by `carpinote-core`.

use capy_note::archive::{self, Payload, PayloadAsset};
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FixtureAsset {
    export_name: String,
    file: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FixtureInput {
    markdown: String,
    doc_json: String,
    meta: String,
    title: String,
    source_version: u64,
    clock_ms: u64,
    #[serde(default)]
    assets: Vec<FixtureAsset>,
    #[serde(default)]
    bundle_file: Option<String>,
}

const CASES: [&str; 5] = ["v3-text", "v3-images", "v4-media", "v4-associated", "v3-history"];

fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("capy-note-fixture-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("stage/assets")).unwrap();
    dir
}

#[test]
fn fixtures_pack_byte_identically_and_unpack_back_to_their_inputs() {
    archive::set_test_free_space_override(Some((u64::MAX / 2, u64::MAX / 2)));
    let root = fixtures_root();
    for case in CASES {
        let dir = root.join(case);
        let input: FixtureInput = serde_json::from_slice(&fs::read(dir.join("input.json")).unwrap()).unwrap();
        let expected = fs::read(dir.join("expected.capynote")).unwrap();
        let temp = temp(case);
        let stage = temp.join("stage");
        let mut payload_assets = Vec::new();
        for (index, asset) in input.assets.iter().enumerate() {
            let bytes = fs::read(dir.join(&asset.file)).unwrap();
            let staged_name = format!("s{index}-{}", asset.export_name);
            fs::write(stage.join("assets").join(&staged_name), &bytes).unwrap();
            payload_assets.push(PayloadAsset { staged_name, export_name: asset.export_name.clone() });
        }
        let bundle_path = match &input.bundle_file {
            Some(file) => {
                let bytes = fs::read(dir.join(file)).unwrap();
                let path = stage.join("history.bundle");
                fs::write(&path, bytes).unwrap();
                Some(path)
            }
            None => None,
        };
        let payload = Payload {
            markdown: input.markdown.clone(),
            doc_json: input.doc_json.clone(),
            meta: input.meta.clone(),
            title: input.title.clone(),
            assets: payload_assets,
            ..Default::default()
        };
        let target = temp.join("packed.capynote");
        archive::pack_at(&target, &stage, &payload, bundle_path.as_deref(), input.clock_ms).unwrap();
        assert_eq!(fs::read(&target).unwrap(), expected, "{case}: packed bytes must match capy");

        let contents = archive::unpack(&expected_path(&dir), &temp.join("unpacked")).unwrap();
        assert_eq!(contents.markdown, input.markdown, "{case}: markdown");
        assert_eq!(contents.doc_json.as_deref(), Some(input.doc_json.as_str()), "{case}: doc.json");
        assert_eq!(contents.title, input.title.trim(), "{case}: title");
        assert_eq!(contents.source_version, input.source_version, "{case}: source version");
        assert_eq!(archive::source_version(&temp.join("packed.capynote")), input.source_version, "{case}: source_version()");
        assert_eq!(contents.assets.len(), input.assets.len(), "{case}: asset count");
        assert_eq!(contents.has_history, input.bundle_file.is_some(), "{case}: has_history");
        for asset in &contents.assets {
            let bytes = fs::read(temp.join("unpacked/assets").join(&asset.staged_name)).unwrap();
            assert_eq!(bytes.len() as u64, asset.size_bytes, "{case}: staged asset size");
        }
        let info = archive::inspect(&temp.join("packed.capynote")).unwrap();
        assert!(info.entries >= 3, "{case}: inspect entries");
        let _ = fs::remove_dir_all(&temp);
    }
}

fn expected_path(dir: &std::path::Path) -> PathBuf {
    dir.join("expected.capynote")
}
