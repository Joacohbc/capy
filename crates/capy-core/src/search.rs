//! Workspace text search on ripgrep's libraries: ignore-aware walk, streaming results, caps and
//! cancellation.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use grep_matcher::Matcher;
use grep_regex::RegexMatcherBuilder;
use grep_searcher::{BinaryDetection, SearcherBuilder, Sink, SinkMatch};
use ignore::overrides::OverrideBuilder;
use serde::{Deserialize, Serialize};

pub const MAX_MATCHES: usize = 5000;
pub const MAX_PER_FILE: usize = 200;
const MAX_LINE_CHARS: usize = 400;
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    /// Comma separated globs, e.g. `src/**, *.rs`.
    pub include: String,
    pub exclude: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LineMatch {
    pub line: u64,
    pub text: String,
    /// `[start, end)` in UTF-16 code units of `text`, so JS can slice directly.
    pub ranges: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileMatches {
    pub path: String,
    pub relative: String,
    pub matches: Vec<LineMatch>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Summary {
    pub files: usize,
    pub matches: usize,
    pub truncated: bool,
    pub cancelled: bool,
}

fn globs(root: &Path, include: &str, exclude: &str) -> Result<ignore::overrides::Override, String> {
    let mut builder = OverrideBuilder::new(root);
    for g in include.split(',').map(str::trim).filter(|g| !g.is_empty()) {
        builder.add(g).map_err(|e| e.to_string())?;
    }
    for g in exclude.split(',').map(str::trim).filter(|g| !g.is_empty()) {
        builder.add(&format!("!{g}")).map_err(|e| e.to_string())?;
    }
    builder.build().map_err(|e| e.to_string())
}

fn utf16_index(text: &str, byte: usize) -> u32 {
    text[..byte.min(text.len())].encode_utf16().count() as u32
}

struct Collect<'m, M: Matcher> {
    matcher: &'m M,
    out: Vec<LineMatch>,
    budget: usize,
    truncated: bool,
}

impl<M: Matcher> Sink for Collect<'_, M> {
    type Error = std::io::Error;

    fn matched(&mut self, _: &grep_searcher::Searcher, m: &SinkMatch<'_>) -> Result<bool, Self::Error> {
        if self.out.len() >= self.budget {
            self.truncated = true;
            return Ok(false);
        }
        let raw = String::from_utf8_lossy(m.bytes());
        let line = raw.trim_end_matches(['\n', '\r']);
        let mut ranges = Vec::new();
        let _ = self.matcher.find_iter(line.as_bytes(), |found| {
            if found.start() < line.len() {
                ranges.push((found.start(), found.end().min(line.len())));
            }
            ranges.len() < 50
        });
        let (text, ranges) = clip(line, ranges);
        self.out.push(LineMatch { line: m.line_number().unwrap_or(0), text, ranges });
        Ok(true)
    }
}

/// Keeps long lines readable: a window around the first match, converted to UTF-16 ranges.
fn clip(line: &str, ranges: Vec<(usize, usize)>) -> (String, Vec<(u32, u32)>) {
    let start = if line.chars().count() <= MAX_LINE_CHARS {
        0
    } else {
        let first = ranges.first().map_or(0, |r| r.0);
        line[..first].char_indices().rev().nth(40).map_or(0, |(i, _)| i)
    };
    let window: String = line[start..].chars().take(MAX_LINE_CHARS).collect();
    let end = start + window.len();
    let prefix = if start > 0 { "…" } else { "" };
    let shift = prefix.encode_utf16().count() as u32;
    let text = format!("{prefix}{}", window.trim_start());
    let trimmed = window.len() - window.trim_start().len();
    let ranges = ranges
        .into_iter()
        .filter(|r| r.0 >= start + trimmed && r.1 <= end)
        .map(|(s, e)| (shift + utf16_index(&line[start + trimmed..], s - start - trimmed), shift + utf16_index(&line[start + trimmed..], e - start - trimmed)))
        .collect();
    (text, ranges)
}

/// Searches `root`, calling `emit` once per file with matches; stops early on `cancel`.
pub fn search(root: &Path, query: &str, opts: &Options, cancel: &AtomicBool, mut emit: impl FnMut(FileMatches)) -> Result<Summary, String> {
    if query.is_empty() {
        return Ok(Summary::default());
    }
    let matcher = RegexMatcherBuilder::new()
        .case_insensitive(!opts.case_sensitive)
        .case_smart(false)
        .word(opts.whole_word)
        .fixed_strings(!opts.regex)
        .build(query)
        .map_err(|e| format!("expresión inválida: {e}"))?;
    let mut searcher = SearcherBuilder::new().binary_detection(BinaryDetection::quit(0)).line_number(true).build();
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .overrides(globs(root, &opts.include, &opts.exclude)?)
        .filter_entry(|e| e.file_name() != ".git")
        .max_filesize(Some(MAX_FILE_BYTES))
        .build();
    let mut summary = Summary::default();
    for entry in walker.flatten() {
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let remaining = MAX_MATCHES - summary.matches;
        let mut sink = Collect { matcher: &matcher, out: Vec::new(), budget: remaining.min(MAX_PER_FILE), truncated: false };
        if searcher.search_path(&matcher, entry.path(), &mut sink).is_err() || sink.out.is_empty() {
            continue;
        }
        summary.files += 1;
        summary.matches += sink.out.len();
        let relative = entry.path().strip_prefix(root).unwrap_or(entry.path()).to_string_lossy().into_owned();
        emit(FileMatches { path: entry.path().to_string_lossy().into_owned(), relative, matches: sink.out, truncated: sink.truncated });
        if summary.matches >= MAX_MATCHES {
            summary.truncated = true;
            break;
        }
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("capy-search-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (f, body) in [
            ("src/a.rs", "let Foo = 1;\nlet foobar = foo();\n"),
            ("src/b.txt", "nothing here\n"),
            ("target/x.rs", "foo\n"),
            ("docs/ñ.md", "año foo año\n"),
        ] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        std::fs::write(root.join(".gitignore"), "target/\n").unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        root
    }

    fn run(root: &Path, q: &str, opts: Options) -> (Vec<FileMatches>, Summary) {
        let mut files = Vec::new();
        let summary = search(root, q, &opts, &AtomicBool::new(false), |f| files.push(f)).unwrap();
        files.sort_by(|a, b| a.relative.cmp(&b.relative));
        (files, summary)
    }

    #[test]
    fn literal_case_insensitive_respects_gitignore() {
        let root = tree("literal");
        let (files, summary) = run(&root, "foo", Options::default());
        assert_eq!(files.iter().map(|f| f.relative.as_str()).collect::<Vec<_>>(), ["docs/ñ.md", "src/a.rs"]);
        assert_eq!(summary.matches, 3);
        let rs = &files[1];
        assert_eq!(rs.matches[1].line, 2);
        assert_eq!(rs.matches[1].ranges, vec![(4, 7), (13, 16)]);
        assert_eq!(files[0].matches[0].ranges, vec![(4, 7)], "ranges are UTF-16 offsets");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn toggles_and_globs() {
        let root = tree("toggles");
        let case = run(&root, "Foo", Options { case_sensitive: true, ..Default::default() }).1;
        assert_eq!(case.matches, 1);
        let word = run(&root, "foo", Options { whole_word: true, ..Default::default() }).1;
        assert_eq!(word.matches, 3);
        let regex = run(&root, r"foo\(\)", Options { regex: true, ..Default::default() }).1;
        assert_eq!(regex.matches, 1);
        let only_md = run(&root, "foo", Options { include: "*.md".into(), ..Default::default() }).0;
        assert_eq!(only_md.len(), 1);
        let no_docs = run(&root, "foo", Options { exclude: "docs/**".into(), ..Default::default() }).0;
        assert!(no_docs.iter().all(|f| !f.relative.starts_with("docs")));
        assert!(search(&root, "(", &Options { regex: true, ..Default::default() }, &AtomicBool::new(false), |_| {}).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancellation_stops_the_walk_and_long_lines_are_clipped() {
        let root = tree("cancel");
        let summary = search(&root, "foo", &Options::default(), &AtomicBool::new(true), |_| panic!("no results expected")).unwrap();
        assert!(summary.cancelled);
        let long = format!("{}needle{}", "x".repeat(1000), "y".repeat(1000));
        let (text, ranges) = clip(&long, vec![(1000, 1006)]);
        assert!(text.starts_with('…') && text.chars().count() <= MAX_LINE_CHARS + 1);
        let (s, e) = ranges[0];
        assert_eq!(&text.encode_utf16().collect::<Vec<_>>()[s as usize..e as usize], &"needle".encode_utf16().collect::<Vec<_>>()[..]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
