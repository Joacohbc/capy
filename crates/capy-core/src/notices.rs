//! What capy told the user last: the notices of the agents, for the bell (D76). The window of capy
//! writes them, and every `capy-web` reads them.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::control::is_hidden;
use crate::private_file::{random_hex, PrivateFile};

pub const MAX_NOTICES: usize = 100;
const MAX_TITLE: usize = 100;
const MAX_TEXT: usize = 1000;
const MAX_PLACE: usize = 200;
const MAX_BYTES: u64 = 2 * 1024 * 1024;
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// An agent wrote to the user.
    Message,
    /// An agent asks something in a panel.
    Question,
    /// An agent finished, or waits.
    Agent,
}

/// What the window tells. `tab` is its id in the layout.
#[derive(Deserialize, Clone, Debug)]
pub struct Draft {
    pub kind: Kind,
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub tab: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Notice {
    pub id: String,
    /// Seconds since 1970.
    pub at: u64,
    pub kind: Kind,
    pub title: String,
    pub text: String,
    pub tab: String,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    notices: Vec<Notice>,
}

pub struct Notices {
    file: PrivateFile,
}

impl Notices {
    pub fn new(state_dir: &Path) -> Self {
        Self { file: PrivateFile::new(state_dir.join("notices"), "notices.json", "la lista de avisos", MAX_BYTES) }
    }

    /// The file that changes when there is a notice. Its folder exists after this call.
    pub fn signal(&self) -> Result<PathBuf, String> {
        self.file.folder().map(|_| self.file.path())
    }

    /// The newest first.
    pub fn list(&self) -> Result<Vec<Notice>, String> {
        let Some(text) = self.file.read()? else { return Ok(vec![]) };
        let stored: Option<Stored> = serde_json::from_str(&text).ok().filter(|stored: &Stored| stored.version == VERSION);
        // Only a history: a broken one starts again.
        Ok(stored.map_or_else(Vec::new, |stored| stored.notices))
    }

    pub fn add(&self, draft: Draft) -> Result<Notice, String> {
        let notice = Notice {
            id: random_hex(8)?,
            at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs()),
            kind: draft.kind,
            title: clean(&draft.title, MAX_TITLE, false),
            text: clean(&draft.text, MAX_TEXT, true),
            tab: clean(&draft.tab, MAX_PLACE, false),
        };
        let _turn = self.file.lock()?;
        let mut notices = self.list()?;
        notices.insert(0, notice.clone());
        notices.truncate(MAX_NOTICES);
        self.write(notices)?;
        Ok(notice)
    }

    pub fn clear(&self) -> Result<(), String> {
        let _turn = self.file.lock()?;
        self.write(vec![])
    }

    fn write(&self, notices: Vec<Notice>) -> Result<(), String> {
        self.file.write(&serde_json::to_vec(&Stored { version: VERSION, notices }).map_err(|e| e.to_string())?)
    }
}

/// Without characters that are not seen or turn the text.
pub fn clean(text: &str, max: usize, lines: bool) -> String {
    let shown = text.chars().filter(|&c| !is_hidden(c) && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
    let plain: String = shown.map(|c| if c.is_control() && !(lines && c == '\n') { ' ' } else { c }).take(max).collect();
    plain.trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("capy-notices-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
        fn notices(&self) -> Notices {
            Notices::new(&self.0)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn draft(text: &str) -> Draft {
        Draft { kind: Kind::Message, title: "Claude".into(), text: text.into(), tab: "t1".into() }
    }

    #[test]
    fn a_file_that_is_not_text_starts_again() {
        let dir = Dir::new("bytes");
        let notices = Notices::new(&dir.0);
        let file = notices.signal().unwrap();
        fs::write(&file, [0xff, 0xfe, b'{']).unwrap();
        assert!(notices.list().unwrap().is_empty());
        notices.add(Draft { kind: Kind::Message, title: "Claude".into(), text: "ok".into(), tab: "t".into() }).unwrap();
        assert_eq!(notices.list().unwrap().len(), 1);
    }

    #[test]
    fn keeps_the_last_ones_newest_first() {
        let dir = Dir::new("last");
        assert!(dir.notices().list().unwrap().is_empty());
        for n in 0..MAX_NOTICES + 5 {
            dir.notices().add(draft(&n.to_string())).unwrap();
        }
        let kept = dir.notices().list().unwrap();
        assert_eq!(kept.len(), MAX_NOTICES);
        assert_eq!((kept[0].text.as_str(), kept[MAX_NOTICES - 1].text.as_str()), ("104", "5"));
        dir.notices().clear().unwrap();
        assert!(dir.notices().list().unwrap().is_empty());
    }

    #[test]
    fn the_file_is_private_and_a_broken_one_starts_again() {
        let dir = Dir::new("private");
        dir.notices().add(draft("one")).unwrap();
        let path = dir.0.join("notices/notices.json");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::write(&path, "{ broken").unwrap();
        assert!(dir.notices().list().unwrap().is_empty());
        dir.notices().add(draft("two")).unwrap();
        assert_eq!(dir.notices().list().unwrap().len(), 1);
    }

    #[test]
    fn a_text_keeps_its_lines_but_nothing_that_deceives() {
        let dir = Dir::new("clean");
        let notice = dir.notices().add(Draft { title: "Cla\nude\u{202e}".into(), text: format!("a\nb\u{7}{}", "ñ".repeat(5000)), ..draft("") }).unwrap();
        assert_eq!(notice.title, "Cla ude");
        assert!(notice.text.starts_with("a\nb ñ"));
        assert_eq!(notice.text.chars().count(), MAX_TEXT);
    }

    #[test]
    fn notices_added_at_once_are_all_kept() {
        let dir = Dir::new("once");
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| dir.notices().add(draft("x")).unwrap());
            }
        });
        assert_eq!(dir.notices().list().unwrap().len(), 8);
    }
}
