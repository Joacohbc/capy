//! A topic as a note (D84): a `.carpi` whose `note.md` is the text of the agents, and whose
//! `doc.json` is what the user edits. What an agent writes goes in both.

use carpinote_core::{extension, is_plain_name, PackAsset, PackInput, AUDIO_EXTS, IMAGE_EXTS, MAX_DOC_VERSION, VIDEO_EXTS};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::io::{Cursor, Read, Seek};

type Fields = Map<String, Value>;

/// The most bytes of `doc.json` and `meta.json` that are read to tell the version of a note.
const MAX_PART: u64 = 16 * 1024 * 1024;
/// Field of `meta.json`: a mark of the `doc.json` that capy made from the text. While it is true, the
/// note says nothing that its text does not.
const MADE_FROM_TEXT: &str = "spaceMemory";
/// The editor keeps a file only if a chip has it.
const FILE_ROLE: &str = "attachment";

/// What an agent reads of a note.
pub struct Said {
    pub text: Vec<u8>,
    pub is_cut: bool,
    /// Another one after any change, also one that the text does not show.
    pub version: String,
    /// The note says nothing that its text does not, and has no attachments, so the version is the one of the text.
    pub is_from_text: bool,
}

/// A file to put in a note.
pub struct Attached {
    /// As the agent wrote it, which its text may name.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Up to `max` bytes of the text. The attachments are not read, however large they are.
pub fn said(note: impl Read + Seek, max: usize) -> Result<Said, String> {
    let mut zip = zip::ZipArchive::new(note).map_err(|e| format!("it is not a note: {e}"))?;
    let mut text = part(&mut zip, "note.md", max as u64 + 1)?.unwrap_or_default();
    let is_cut = text.len() > max;
    text.truncate(max);
    let doc = part(&mut zip, "doc.json", MAX_PART)?.unwrap_or_default();
    let meta: Value = part(&mut zip, "meta.json", MAX_PART)?.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    // The text names an attachment, but does not tell what is in it.
    let is_from_text = meta[MADE_FROM_TEXT] == super::version_of(&doc) && !zip.file_names().any(|name| name.starts_with("assets/"));
    let version = if is_from_text {
        // The one that the same text had as a plain file.
        super::version_of(&text)
    } else {
        let mut parts = Vec::new();
        for index in 0..zip.len() {
            let entry = zip.by_index_raw(index).map_err(|e| e.to_string())?;
            if !matches!(entry.name(), "meta.json" | "history.bundle") {
                parts.push(format!("{} {} {}", entry.name(), entry.crc32(), entry.size()));
            }
        }
        super::version_of(parts.join("\n").as_bytes())
    };
    Ok(Said { text, is_cut, version, is_from_text })
}

/// Only the start of the text, for a list.
pub fn start(note: impl Read + Seek, max: usize) -> Result<(Vec<u8>, bool), String> {
    let mut zip = zip::ZipArchive::new(note).map_err(|e| format!("it is not a note: {e}"))?;
    let mut text = part(&mut zip, "note.md", max as u64 + 1)?.unwrap_or_default();
    let is_cut = text.len() > max;
    text.truncate(max);
    Ok((text, is_cut))
}

/// A picture of the note. None: it has none with that name, or it is not a picture.
pub fn picture(note: impl Read + Seek, name: &str, max: u64) -> Result<Option<Vec<u8>>, String> {
    if !is_plain_name(name) || !IMAGE_EXTS.contains(&extension(name).as_str()) {
        return Ok(None);
    }
    let mut zip = zip::ZipArchive::new(note).map_err(|e| format!("it is not a note: {e}"))?;
    let bytes = part(&mut zip, &format!("assets/{name}"), max + 1)?;
    if bytes.as_ref().is_some_and(|bytes| bytes.len() as u64 > max) {
        return Err(format!("{name} has more than {} MB", max / 1024 / 1024));
    }
    Ok(bytes)
}

fn part<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str, max: u64) -> Result<Option<Vec<u8>>, String> {
    let entry = match zip.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    entry.take(max).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(Some(bytes))
}

pub enum How {
    /// The text is all that the note says; it keeps the attachments that it names.
    Replace,
    /// At the end, without touching what the user wrote.
    Add,
}

/// Writing opens the whole note, and a small one may say that it has a lot inside. An entry with more
/// than it says does not open.
fn check_opens(note: &[u8]) -> Result<(), String> {
    if note.is_empty() {
        return Ok(());
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(note)).map_err(|e| format!("it is not a note: {e}"))?;
    let mut total = 0u64;
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(|e| e.to_string())?;
        if matches!(entry.name(), "note.md" | "doc.json" | "meta.json") && entry.size() > MAX_PART {
            return Err(format!("its {} has more than {} MB", entry.name(), MAX_PART / 1024 / 1024));
        }
        total = total.saturating_add(entry.size());
    }
    if total > super::MAX_OPEN {
        return Err(format!("it has more than {} MB inside, and only the user can change it", super::MAX_OPEN / 1024 / 1024));
    }
    Ok(())
}

/// The text of a note and all its attachments, by name. In Spanish, like [`super::Docs::add`].
pub fn unpacked(note: &[u8]) -> Result<(String, Vec<(String, Vec<u8>)>), String> {
    check_opens(note)?;
    let opened = carpinote_core::open(note)?;
    let assets = opened.assets.iter().map(|asset| {
        if !is_plain_name(&asset.asset_name) {
            return Err(format!("El nombre del adjunto {} no sirve para un archivo", super::one_line(&asset.asset_name)));
        }
        Ok((asset.asset_name.clone(), carpinote_core::asset_bytes(note, asset.entry_index)?))
    });
    let assets = assets.collect::<Result<_, String>>()?;
    Ok((opened.markdown, assets))
}

/// The note `known`, or a new one, once `text` is written in it.
pub fn written(title: &str, known: Option<&[u8]>, text: &str, how: How, files: &[Attached], now_ms: u64) -> Result<Vec<u8>, String> {
    let known_bytes = known.unwrap_or_default();
    check_opens(known_bytes)?;
    let old = carpinote_core::open(known_bytes)?;
    if let Some(why) = &old.read_only_reason {
        return Err(why.clone());
    }
    if old.source_version > MAX_DOC_VERSION {
        return Err("a newer capy wrote it".into());
    }
    let seed = format!("{now_ms:x}{:x}", super::mark_of(text.as_bytes()) as u32);
    let title = if old.title.trim().is_empty() { title } else { old.title.trim() };
    let old_doc = old.doc_json.clone().unwrap_or_else(|| carpinote_core::doc_json_from_markdown(title, &old.markdown, &[], &format!("{seed}o")));
    let mut old_doc: Value = serde_json::from_str(&old_doc).map_err(|e| format!("its doc.json is not valid: {e}"))?;
    let was_from_text = serde_json::from_str::<Value>(&old.meta).is_ok_and(|meta| old.doc_json.as_ref().is_some_and(|doc| meta[MADE_FROM_TEXT] == super::version_of(doc.as_bytes())));
    let mut chips = Vec::new();
    each_chip(&old_doc, &mut |chip| chips.push(chip.clone()));

    let mut text = text.to_string();
    let mut assets: Vec<PackAsset> = Vec::new();
    let mut names: BTreeSet<String> = old.assets.iter().map(|asset| asset.asset_name.to_lowercase()).collect();
    let new: Vec<Fields> = files.iter().map(|file| attach(file, &mut names, &mut assets)).collect();
    text = pointed(&text, files, &new, |name| old.assets.iter().any(|asset| asset.asset_name == name));
    chips.extend(new.iter().cloned());
    let made = |text: &str| -> Result<Value, String> { serde_json::from_str(&carpinote_core::doc_json_from_markdown(title, text, &chips, &seed)).map_err(|e| e.to_string()) };
    let mut doc = made(&text)?;
    // The agent gave them to be seen, and the editor drops what no chip shows.
    let used = paths_in(&doc);
    let missing: Vec<String> = new.iter().filter(|chip| !used.contains(path_of(chip))).map(line_for).collect();
    if !missing.is_empty() {
        text = format!("{}\n\n{}\n", text.trim_end(), missing.join("\n\n")).trim_start().to_string();
        doc = made(&text)?;
    }

    let is_empty = old.markdown.trim().is_empty() && (old.doc_json.is_none() || old_doc["blocks"].as_array().is_some_and(Vec::is_empty));
    // What the user wrote may use an attachment in a way that capy does not know.
    let keeps_all = matches!(how, How::Add) && !is_empty;
    let (markdown, is_from_text) = match how {
        How::Add if !is_empty => {
            let blocks = doc["blocks"].as_array_mut().map(std::mem::take).unwrap_or_default();
            let version = old_doc["version"].as_u64().max(doc["version"].as_u64());
            old_doc["blocks"].as_array_mut().ok_or("its doc.json has no blocks")?.extend(blocks);
            old_doc["version"] = json!(version);
            doc = std::mem::take(&mut old_doc);
            (format!("{}\n\n{text}", old.markdown.trim_end()), was_from_text)
        }
        _ => (text, true),
    };
    let used = paths_in(&doc);
    for asset in old.assets.iter().filter(|asset| keeps_all || used.contains(&asset.archive_path)) {
        if asset.archive_path != format!("assets/{}", asset.asset_name) || !is_plain_name(&asset.asset_name) {
            return Err(format!("capy cannot write its attachment {} again: the user has to change its name in the note", asset.archive_path));
        }
        assets.push(PackAsset { export_name: asset.asset_name.clone(), bytes: carpinote_core::asset_bytes(known_bytes, asset.entry_index)? });
    }
    let bundle = old.history_bundle.as_ref().map(|bundle| carpinote_core::bundle_bytes(known_bytes, bundle.entry_index)).transpose()?;
    let doc_json = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    let mut meta: Value = serde_json::from_str(&old.meta).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    let fields = meta.as_object_mut().expect("an object");
    fields.remove(MADE_FROM_TEXT);
    if is_from_text {
        fields.insert(MADE_FROM_TEXT.into(), super::version_of(doc_json.as_bytes()).into());
    }
    let note = carpinote_core::pack(PackInput { markdown, doc_json, meta: meta.to_string(), title: title.into(), assets, bundle, source_version: old.source_version }, now_ms)?;
    if !files.is_empty() && note.len() > super::MAX_NOTE {
        return Err(format!("with these files the note would have more than {} MB: use another topic, or leave out some", super::MAX_NOTE / 1024 / 1024));
    }
    Ok(note)
}

/// The chips of a document, in its blocks and in the cells of its tables.
fn each_chip(node: &Value, take: &mut impl FnMut(&Fields)) {
    match node {
        Value::Object(chip) if chip.get("type").is_some_and(|kind| kind == "chip" || kind == "image") => take(chip),
        Value::Object(fields) => ["blocks", "children", "rows"].iter().filter_map(|name| fields.get(*name)).for_each(|inner| each_chip(inner, take)),
        Value::Array(items) => items.iter().for_each(|inner| each_chip(inner, take)),
        _ => {}
    }
}

fn path_of(chip: &Fields) -> &str {
    chip.get("archivePath").and_then(Value::as_str).unwrap_or_default()
}

/// The attachments that a document has, with the files behind each one.
fn paths_in(doc: &Value) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    each_chip(doc, &mut |chip| {
        let files = chip.get("files").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object);
        paths.extend(files.chain([chip]).map(path_of).filter(|path| !path.is_empty()).map(String::from));
    });
    paths
}

/// The chip that shows a file, which goes to `assets`. What is not a picture, a video or a sound is
/// shown as a card with its name.
fn attach(file: &Attached, names: &mut BTreeSet<String>, assets: &mut Vec<PackAsset>) -> Fields {
    let name = free_name(&file.path, names);
    let kind = extension(&name);
    let chip_of = |name: &str, bytes: &[u8], (width, height): (u32, u32)| {
        let chip = json!({ "type": "chip", "archivePath": format!("assets/{name}"), "assetName": name, "caption": "", "width": width, "height": height, "sizeBytes": bytes.len() });
        match chip {
            Value::Object(chip) => chip,
            _ => unreachable!(),
        }
    };
    let is_shown = [&IMAGE_EXTS[..], &VIDEO_EXTS, &AUDIO_EXTS].iter().any(|all| all.contains(&kind.as_str()));
    let chip = if is_shown {
        let mut chip = chip_of(&name, &file.bytes, image_size(&file.bytes).unwrap_or((640, 400)));
        if !IMAGE_EXTS.contains(&kind.as_str()) {
            chip.insert("media".into(), if VIDEO_EXTS.contains(&kind.as_str()) { "video" } else { "audio" }.into());
        }
        chip
    } else {
        let card_name = free_name(&format!("{name}.svg"), names);
        let card = card(&name, file.bytes.len());
        let mut chip = chip_of(&card_name, &card, CARD);
        chip.insert("caption".into(), name.clone().into());
        chip.insert("files".into(), json!([{ "archivePath": format!("assets/{name}"), "assetName": name, "role": FILE_ROLE }]));
        assets.push(PackAsset { export_name: card_name, bytes: card });
        chip
    };
    assets.push(PackAsset { export_name: name, bytes: file.bytes.clone() });
    chip
}

/// A name takes up to 255 bytes.
const MAX_STEM: usize = 180;
const MAX_KIND: usize = 30;

/// The name of a file, safe in any system and not taken yet, also where capitals do not count.
fn free_name(path: &str, names: &mut BTreeSet<String>) -> String {
    let given = path.rsplit('/').next().unwrap_or_default();
    // Without what would end the address in Markdown.
    let clean: String = given.chars().map(|c| if c.is_control() || "\\:<>\"|?*()[]".contains(c) { '-' } else { c }).collect();
    let clean = clean.trim_start_matches('.').trim_end_matches([' ', '.']).trim();
    let clean = if is_plain_name(clean) { clean.to_string() } else { format!("file-{}", clean.trim_start_matches('-')).trim_end_matches('-').to_string() };
    let (stem, kind) = clean.rsplit_once('.').map_or((clean.as_str(), String::new()), |(stem, kind)| (stem, format!(".{kind}")));
    // With room for a number and for the card.
    let stem = &stem[..stem.floor_char_boundary(MAX_STEM)];
    let kind = if kind.len() > MAX_KIND { String::new() } else { kind };
    let clean = format!("{stem}{kind}");
    let name = (1..).map(|n| if n == 1 { clean.clone() } else { format!("{stem}-{n}{kind}") }).find(|name| !names.contains(&name.to_lowercase())).expect("there is always another number");
    names.insert(name.to_lowercase());
    name
}

/// The text with its references to the files leading to their attachments. Relative to any folder,
/// because the paths arrive complete and the agent wrote them from its own.
fn pointed(text: &str, files: &[Attached], chips: &[Fields], is_old: impl Fn(&str) -> bool) -> String {
    let to = |target: &str| {
        let target = target.trim().trim_start_matches("./");
        // With that address the text speaks of the one that the note already has.
        if target.is_empty() || target.strip_prefix("assets/").is_some_and(&is_old) {
            return None;
        }
        let target = target.strip_prefix("assets/").unwrap_or(target);
        let is_it = |file: &&Attached| file.path == target || file.path.strip_suffix(target).is_some_and(|rest| rest.ends_with('/'));
        files.iter().position(|file| is_it(&file)).map(|at| path_of(&chips[at]))
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        let (before, after) = rest.split_at(at + 2);
        let end = after.find(')').unwrap_or(after.len());
        out += before;
        out += to(&after[..end]).unwrap_or(&after[..end]);
        rest = &after[end..];
    }
    out + rest
}

fn line_for(chip: &Fields) -> String {
    let path = path_of(chip);
    let given = chip.get("caption").and_then(Value::as_str).filter(|caption| !caption.is_empty());
    let caption = given.unwrap_or_else(|| path.trim_start_matches("assets/"));
    match chip.get("media").and_then(Value::as_str) {
        Some("video") => format!("[Video: {caption}]({path})"),
        Some("audio") => format!("[Audio: {caption}]({path})"),
        _ => format!("![{caption}]({path})"),
    }
}

const CARD: (u32, u32) = (360, 64);

fn card(name: &str, bytes: usize) -> Vec<u8> {
    let short: String = if name.chars().count() > 36 { name.chars().take(35).chain(['…']).collect() } else { name.into() };
    let safe = short.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let size = if bytes < 1024 * 1024 { format!("{} KB", bytes.div_ceil(1024)) } else { format!("{:.1} MB", bytes as f64 / 1_048_576.0) };
    let (width, height) = CARD;
    // Colors that are read on a light and on a dark page: a picture does not know the theme.
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" font-family=\"sans-serif\"><rect x=\"1\" y=\"1\" width=\"358\" height=\"62\" rx=\"8\" fill=\"#f4f4f5\" stroke=\"#a1a1aa\"/><path d=\"M20 16h12l8 8v24H20z M32 16v8h8\" fill=\"none\" stroke=\"#52525b\" stroke-width=\"2\"/><text x=\"54\" y=\"29\" font-size=\"14\" fill=\"#18181b\">{safe}</text><text x=\"54\" y=\"47\" font-size=\"12\" fill=\"#52525b\">{size}</text></svg>"
    )
    .into_bytes()
}

/// Width and height of a PNG, GIF, JPEG or WebP, from its header.
fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let be16 = |at: usize| Some(u32::from(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
    let le16 = |at: usize| Some(u32::from(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
    let be32 = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let le24 = |at: usize| bytes.get(at..at + 3).map(|b| u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16);
    let size = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (be32(16)?, be32(20)?)
    } else if bytes.starts_with(b"GIF8") {
        (le16(6)?, le16(8)?)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12)? == b"WEBP" {
        match bytes.get(12..16)? {
            b"VP8X" => (le24(24)? + 1, le24(27)? + 1),
            b"VP8 " => (le16(26)? & 0x3fff, le16(28)? & 0x3fff),
            b"VP8L" => {
                let bits = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
                ((bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1)
            }
            _ => return None,
        }
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        let mut at = 2;
        loop {
            let (mark, kind) = (*bytes.get(at)?, *bytes.get(at + 1)?);
            if mark != 0xff {
                return None;
            }
            match kind {
                0xff => at += 1,
                0xc0..=0xcf if !matches!(kind, 0xc4 | 0xc8 | 0xcc) => break (be16(at + 7)?, be16(at + 5)?),
                _ => at += 2 + be16(at + 2)?.max(2) as usize,
            }
        }
    } else {
        return None;
    };
    (size.0 > 0 && size.1 > 0).then_some(size)
}
