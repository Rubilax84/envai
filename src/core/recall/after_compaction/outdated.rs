//! Which files an excerpt names have changed since it was written, so an
//! agent reading it is told "possibly outdated" rather than trusting a
//! line number or a decision about code that moved. A name is a word with a
//! slash or a file extension; a relative one is read from the session's
//! folder. Each file is looked at once a request (its modification time,
//! never its content), and at most [`MAX_FILES`] of them.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::core::utc;

/// Files looked at in one request: each is one `stat` before the reply.
pub(super) const MAX_FILES: usize = 16;
/// Files named in one label; more are not said.
const NAMED: usize = 2;
const TRIM: &[char] = &[
    '.', ',', ';', ':', '(', ')', '[', ']', '{', '}', '"', '\'', '`', '*', '!', '?', '<', '>',
];
const MAX_EXTENSION: usize = 6;
const MAX_PATH_BYTES: usize = 512;

pub(super) struct Outdated<'a> {
    cwd: Option<&'a Path>,
    changed: HashMap<PathBuf, Option<SystemTime>>,
}

impl<'a> Outdated<'a> {
    /// `cwd` is the session's folder; a relative one is none.
    pub(super) fn new(cwd: Option<&'a Path>) -> Self {
        Self {
            cwd: cwd.filter(|cwd| cwd.is_absolute()),
            changed: HashMap::new(),
        }
    }

    /// The files `text` names that changed after the minute `time`
    /// (`YYYY-MM-DD HH:MM`, UTC), as they are named, at most [`NAMED`].
    pub(super) fn since(&mut self, text: &str, time: &str) -> Vec<String> {
        let Some(written) = minute_end(time) else {
            return Vec::new();
        };
        let mut named = Vec::new();
        for word in text.split_whitespace().map(|word| word.trim_matches(TRIM)) {
            if named.len() >= NAMED {
                break;
            }
            let Some(path) = self.resolve(word) else {
                continue;
            };
            if self.modified(path).is_some_and(|at| at > written)
                && !named.iter().any(|n| n == word)
            {
                named.push(word.to_owned());
            }
        }
        named
    }

    fn resolve(&self, word: &str) -> Option<PathBuf> {
        if !looks_like_file(word) {
            return None;
        }
        match word.starts_with('/') {
            true => Some(PathBuf::from(word)),
            false => Some(self.cwd?.join(word)),
        }
    }

    /// The file's modification time, looked at once; none past [`MAX_FILES`].
    fn modified(&mut self, path: PathBuf) -> Option<SystemTime> {
        if let Some(known) = self.changed.get(&path) {
            return *known;
        }
        if self.changed.len() >= MAX_FILES {
            return None;
        }
        let at = fs::metadata(&path).and_then(|found| found.modified()).ok();
        self.changed.insert(path, at);
        at
    }
}

/// A path or a `name.ext`, never a URL, a version or a home-relative path.
fn looks_like_file(word: &str) -> bool {
    if word.is_empty()
        || word.len() > MAX_PATH_BYTES
        || word.contains("://")
        || word.starts_with('~')
    {
        return false;
    }
    if word.contains('/') {
        return true;
    }
    let Some((stem, extension)) = word.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && (1..=MAX_EXTENSION).contains(&extension.len())
        && extension.chars().all(|c| c.is_ascii_alphanumeric())
        && extension.chars().any(|c| c.is_ascii_alphabetic())
}

/// The end of the minute `YYYY-MM-DD HH:MM`: a file changed within the
/// minute an entry was written in may be what it wrote about.
fn minute_end(time: &str) -> Option<SystemTime> {
    let start = utc::parse(&format!("{}:00Z", time.replacen(' ', "T", 1)))?;
    Some(start + Duration::from_secs(60))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_modified(path: &Path, at: SystemTime) {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    #[test]
    fn a_file_changed_after_the_entry_is_named_and_one_older_is_not() {
        let folder = tempfile::tempdir().unwrap();
        let changed = folder.path().join("changed.rs");
        let older = folder.path().join("older.rs");
        fs::write(&changed, "x").unwrap();
        fs::write(&older, "x").unwrap();
        let entry = utc::parse("2026-12-10T10:00:00Z").unwrap();
        set_modified(&changed, entry + Duration::from_secs(3600));
        set_modified(&older, entry - Duration::from_secs(3600));
        let mut outdated = Outdated::new(Some(folder.path()));
        let text = format!(
            "see `changed.rs`, older.rs, missing.rs and {}",
            changed.display()
        );
        assert_eq!(
            outdated.since(&text, "2026-12-10 10:00"),
            ["changed.rs", changed.display().to_string().as_str()]
        );
        assert_eq!(outdated.changed.len(), 3, "each file looked at once");
    }

    #[test]
    fn urls_versions_and_plain_words_are_not_files() {
        for word in [
            "https://x.io/a.rs",
            "0.19.0",
            "v1.2",
            "word",
            "~/.zshrc",
            "a.",
            ".rs",
        ] {
            assert!(!looks_like_file(word), "{word}");
        }
        for word in ["src/lib.rs", "Cargo.toml", "/etc/hosts", "README.md"] {
            assert!(looks_like_file(word), "{word}");
        }
        let mut no_cwd = Outdated::new(Some(Path::new("relative")));
        assert!(no_cwd.since("lib.rs", "2026-12-10 10:00").is_empty());
        assert!(no_cwd.since("/etc/hosts", "not a time").is_empty());
    }

    #[test]
    fn no_more_than_max_files_are_looked_at() {
        let folder = tempfile::tempdir().unwrap();
        let text: String = (0..MAX_FILES + 5).map(|i| format!("f{i}.rs ")).collect();
        let mut outdated = Outdated::new(Some(folder.path()));
        outdated.since(&text, "2026-12-10 10:00");
        assert_eq!(outdated.changed.len(), MAX_FILES);
    }
}
