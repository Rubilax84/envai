//! Remembers the folder each Claude transcript or Codex rollout ran in, so
//! folder scope reads a file's first lines once, not on every call. One file
//! per agent beside the recall cache, private like it (0700 directory, 0600
//! file), each entry valid while the file's length and mtime are the ones
//! recorded: the same invalidation as the term cache.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::cache::Stamp;
use crate::core::fsutil;

/// Codex rollouts' book.
pub const CODEX_BOOK: &str = "codex-cwds-v1.json";
/// The folders Antigravity conversations ran in, read from their databases.
pub const ANTIGRAVITY_BOOK: &str = "antigravity-cwds-v1.json";
/// Claude transcripts' book: v2 since a first line over 64 KB no longer
/// hides the folder, which v1 remembered as none.
pub const CLAUDE_BOOK: &str = "claude-cwds-v2.json";
/// Books an older envai kept, which the mask sweep deletes.
pub const RETIRED_BOOKS: &[&str] = &["claude-cwds-v1.json"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Known {
    length: u64,
    /// Nanoseconds as text: JSON numbers do not carry a u128 whole.
    written: String,
    cwd: Option<PathBuf>,
}

impl Known {
    fn holds_for(&self, stamp: Stamp) -> bool {
        self.length == stamp.length && self.written == stamp.written.to_string()
    }
}

/// The remembered folders, read once per call and written back only when
/// something changed. Rollouts not looked up this call are forgotten.
pub struct CwdBook {
    file: Option<PathBuf>,
    known: BTreeMap<PathBuf, Known>,
    seen: BTreeMap<PathBuf, Known>,
    changed: bool,
}

impl CwdBook {
    /// The book `name` kept in `cache_dir`; an empty path keeps nothing.
    pub fn open(cache_dir: &Path, name: &str) -> Self {
        let file = (!cache_dir.as_os_str().is_empty()).then(|| cache_dir.join(name));
        let known = file
            .as_ref()
            .and_then(|file| fs::read(file).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            file,
            known,
            seen: BTreeMap::new(),
            changed: false,
        }
    }

    /// The folder `path` ran in: remembered while its stamp holds, else `read`.
    pub fn cwd(
        &mut self,
        path: &Path,
        stamp: Stamp,
        read: impl FnOnce(&Path) -> Option<PathBuf>,
    ) -> Option<PathBuf> {
        let known = match self.known.get(path).filter(|known| known.holds_for(stamp)) {
            Some(known) => known.clone(),
            None => {
                self.changed = true;
                Known {
                    length: stamp.length,
                    written: stamp.written.to_string(),
                    cwd: read(path),
                }
            }
        };
        let cwd = known.cwd.clone();
        self.seen.insert(path.to_path_buf(), known);
        cwd
    }

    /// Best effort, like the term cache: a failed write only means reading again.
    pub fn save(self) {
        let Some(file) = self.file else {
            return;
        };
        if !self.changed && self.seen.len() == self.known.len() {
            return;
        }
        let Some(dir) = file.parent() else {
            return;
        };
        let Ok(bytes) = serde_json::to_vec(&self.seen) else {
            return;
        };
        if fsutil::private_dir(dir).is_ok() {
            let _ = fsutil::write_atomic(&file, &bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const STAMP: Stamp = Stamp {
        length: 100,
        written: 1_765_000_000_123_456_789,
    };

    fn look(dir: &Path, path: &str, stamp: Stamp, reads: &Cell<usize>) -> Option<PathBuf> {
        let mut book = CwdBook::open(dir, CODEX_BOOK);
        let cwd = book.cwd(Path::new(path), stamp, |_| {
            reads.set(reads.get() + 1);
            Some(PathBuf::from("/w/app"))
        });
        book.save();
        cwd
    }

    #[test]
    fn a_known_stamp_reads_nothing_and_a_changed_one_reads_again() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("recall");
        let reads = Cell::new(0);
        assert_eq!(
            look(&cache, "/r/a.jsonl", STAMP, &reads).unwrap(),
            Path::new("/w/app")
        );
        assert_eq!(reads.get(), 1);
        assert_eq!(
            look(&cache, "/r/a.jsonl", STAMP, &reads).unwrap(),
            Path::new("/w/app")
        );
        assert_eq!(reads.get(), 1, "a warm call reads no rollout");

        let longer = Stamp {
            length: 101,
            ..STAMP
        };
        look(&cache, "/r/a.jsonl", longer, &reads);
        assert_eq!(reads.get(), 2, "a new length reads again");
        let rewritten = Stamp {
            written: longer.written + 1,
            ..longer
        };
        look(&cache, "/r/a.jsonl", rewritten, &reads);
        assert_eq!(reads.get(), 3, "a new mtime reads again");
        look(&cache, "/r/b.jsonl", rewritten, &reads);
        assert_eq!(reads.get(), 4, "another rollout is its own entry");
    }

    #[test]
    fn the_book_is_private_forgets_unseen_rollouts_and_keeps_none() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("recall");
        let reads = Cell::new(0);
        look(&cache, "/r/a.jsonl", STAMP, &reads);
        let file = cache.join(CODEX_BOOK);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&cache), 0o700);
        assert_eq!(mode(&file), 0o600);

        look(&cache, "/r/b.jsonl", STAMP, &reads);
        let kept: BTreeMap<PathBuf, Known> =
            serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(kept.keys().collect::<Vec<_>>(), [Path::new("/r/b.jsonl")]);

        let mut book = CwdBook::open(&cache, CODEX_BOOK);
        assert_eq!(book.cwd(Path::new("/r/none.jsonl"), STAMP, |_| None), None);
        book.save();
        let mut book = CwdBook::open(&cache, CODEX_BOOK);
        let cwd = book.cwd(Path::new("/r/none.jsonl"), STAMP, |_| panic!("re-read"));
        assert_eq!(cwd, None, "a rollout with no folder is remembered too");

        let mut book = CwdBook::open(Path::new(""), CODEX_BOOK);
        book.cwd(Path::new("/r/a.jsonl"), STAMP, |_| None);
        book.save();
    }
}
