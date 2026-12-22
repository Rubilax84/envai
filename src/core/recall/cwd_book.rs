//! Remembers the folder each Claude transcript or Codex rollout ran in, so
//! folder scope reads a file's first lines once, not on every call. One file
//! per agent beside the recall cache, private like it (0700 directory, 0600
//! file), each entry valid while the file's length and mtime are the ones
//! recorded: the same invalidation as the term cache. A read that failed is
//! not remembered: it says nothing of the folder, and the next call reads
//! again.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::cache::Stamp;
use crate::core::fsutil;

/// Codex rollouts' book. Each book has a new name since a failed read is no
/// longer remembered as no folder, which the older ones may hold.
pub const CODEX_BOOK: &str = "codex-cwds-v2.json";
/// The folders Antigravity conversations ran in, read from their databases.
pub const ANTIGRAVITY_BOOK: &str = "antigravity-cwds-v2.json";
/// Claude transcripts' book.
pub const CLAUDE_BOOK: &str = "claude-cwds-v3.json";
/// Books an older envai kept, which the mask sweep deletes.
pub const RETIRED_BOOKS: &[&str] = &[
    "claude-cwds-v1.json",
    "claude-cwds-v2.json",
    "codex-cwds-v1.json",
    "antigravity-cwds-v1.json",
];

/// A read that takes less, and does not fail, is no reason to stop reading.
const SLOW: Duration = Duration::from_millis(250);
/// What a failed read counts for at least: it is read again at each call, so
/// many quick failures must not add up to a wait of seconds each time.
const FAILED: Duration = Duration::from_millis(100);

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

/// How long the slow and the failed reads of one call may take in all.
struct Patience {
    left: Duration,
}

impl Patience {
    fn is_out(&self) -> bool {
        self.left.is_zero()
    }

    fn spend(&mut self, took: Duration, has_failed: bool) {
        let counted = match has_failed {
            true => took.max(FAILED),
            false if took >= SLOW => took,
            false => return,
        };
        self.left = self.left.saturating_sub(counted);
    }
}

/// The remembered folders, read once per call and written back only when
/// something changed. Rollouts not looked up this call are forgotten.
pub struct CwdBook {
    file: Option<PathBuf>,
    known: BTreeMap<PathBuf, Known>,
    seen: BTreeMap<PathBuf, Known>,
    changed: bool,
    /// None where reads are waited for however long they take.
    patience: Option<Patience>,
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
            patience: None,
        }
    }

    /// The same, but once slow and failed reads took `most` in all, what is
    /// not remembered is not read in this call any more.
    pub fn patient_for(mut self, most: Duration) -> Self {
        self.patience = Some(Patience { left: most });
        self
    }

    /// The folder `path` ran in: remembered while its stamp holds, else
    /// `read`. Where it cannot be read, the one it had when it was read last:
    /// a session that goes on is still in its folder.
    pub fn cwd(
        &mut self,
        path: &Path,
        stamp: Stamp,
        read: impl FnOnce(&Path) -> io::Result<Option<PathBuf>>,
    ) -> Option<PathBuf> {
        let before = self.known.get(path).cloned();
        let known = match before {
            Some(known) if known.holds_for(stamp) => known,
            // Kept under its old stamp, so the next call reads again.
            before => match self.read(path, read) {
                Some(cwd) => {
                    self.changed = true;
                    Known {
                        length: stamp.length,
                        written: stamp.written.to_string(),
                        cwd,
                    }
                }
                None => before?,
            },
        };
        let cwd = known.cwd.clone();
        self.seen.insert(path.to_path_buf(), known);
        cwd
    }

    /// What `read` says of `path`; none where it fails or there is no
    /// patience left for it.
    fn read(
        &mut self,
        path: &Path,
        read: impl FnOnce(&Path) -> io::Result<Option<PathBuf>>,
    ) -> Option<Option<PathBuf>> {
        if self.patience.as_ref().is_some_and(Patience::is_out) {
            return None;
        }
        let began = Instant::now();
        let told = read(path);
        if let Some(patience) = &mut self.patience {
            patience.spend(began.elapsed(), told.is_err());
        }
        told.ok()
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
            Ok(Some(PathBuf::from("/w/app")))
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
        assert_eq!(
            book.cwd(Path::new("/r/none.jsonl"), STAMP, |_| Ok(None)),
            None
        );
        book.save();
        let mut book = CwdBook::open(&cache, CODEX_BOOK);
        let cwd = book.cwd(Path::new("/r/none.jsonl"), STAMP, |_| panic!("re-read"));
        assert_eq!(cwd, None, "a rollout with no folder is remembered too");

        let mut book = CwdBook::open(Path::new(""), CODEX_BOOK);
        book.cwd(Path::new("/r/a.jsonl"), STAMP, |_| Ok(None));
        book.save();
    }

    fn fails(_: &Path) -> io::Result<Option<PathBuf>> {
        Err(io::ErrorKind::TimedOut.into())
    }

    #[test]
    fn a_failed_read_is_not_remembered_and_the_next_call_reads_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = Path::new("/r/a.jsonl");
        let mut book = CwdBook::open(dir.path(), CODEX_BOOK);
        assert_eq!(book.cwd(path, STAMP, fails), None);
        book.save();
        let reads = Cell::new(0);
        let cwd = look(dir.path(), "/r/a.jsonl", STAMP, &reads);
        assert_eq!((cwd, reads.get()), (Some("/w/app".into()), 1));
    }

    #[test]
    fn a_session_that_goes_on_keeps_its_folder_where_it_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let (path, reads) = (Path::new("/r/a.jsonl"), Cell::new(0));
        look(dir.path(), "/r/a.jsonl", STAMP, &reads);
        let longer = Stamp {
            length: 101,
            ..STAMP
        };
        for n in 0..2 {
            let mut book = CwdBook::open(dir.path(), CODEX_BOOK);
            let cwd = book.cwd(path, longer, fails);
            assert_eq!(cwd, Some("/w/app".into()), "of the read before");
            // Another one is news, so the book is written.
            let other = PathBuf::from(format!("/r/{n}.jsonl"));
            book.cwd(&other, STAMP, |_| Ok(None));
            book.save();
        }
        look(dir.path(), "/r/a.jsonl", longer, &reads);
        assert_eq!(reads.get(), 2, "and it is read again");
        look(dir.path(), "/r/a.jsonl", longer, &reads);
        assert_eq!(reads.get(), 2, "then remembered");
    }

    #[test]
    fn once_patience_is_out_only_what_is_remembered_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let reads = Cell::new(0);
        look(dir.path(), "/r/known.jsonl", STAMP, &reads);
        let most = Duration::from_millis(1);
        let mut book = CwdBook::open(dir.path(), CODEX_BOOK).patient_for(most);
        let slow = |_: &Path| {
            std::thread::sleep(Duration::from_millis(5));
            fails(Path::new(""))
        };
        assert_eq!(book.cwd(Path::new("/r/slow.jsonl"), STAMP, slow), None);
        let unread = book.cwd(Path::new("/r/b.jsonl"), STAMP, |_| panic!("read"));
        assert_eq!(unread, None);
        let known = book.cwd(Path::new("/r/known.jsonl"), STAMP, |_| panic!("read"));
        assert_eq!(known, Some("/w/app".into()));
        book.save();
        look(dir.path(), "/r/b.jsonl", STAMP, &reads);
        assert_eq!(reads.get(), 2, "the one passed over is read the next time");
    }

    #[test]
    fn slow_and_failed_reads_use_patience_up_and_quick_ones_do_not() {
        let mut patience = Patience { left: SLOW * 2 };
        let quick = SLOW - Duration::from_millis(1);
        for _ in 0..100 {
            patience.spend(quick, false);
        }
        assert_eq!(patience.left, SLOW * 2);
        patience.spend(SLOW, false);
        assert!(!patience.is_out());
        patience.spend(quick, true);
        assert!(!patience.is_out());
        patience.spend(quick, true);
        assert!(patience.is_out());
    }

    #[test]
    fn a_failure_however_quick_is_counted_as_a_wait() {
        let mut patience = Patience { left: FAILED * 2 };
        patience.spend(Duration::ZERO, true);
        assert_eq!(patience.left, FAILED);
        patience.spend(Duration::ZERO, true);
        assert!(patience.is_out());
    }
}
