//! What a usage reader found last time, kept for the dashboard's minute:
//! when the newest transcript is the same file, of the same size, written
//! at the same moment, nothing was added since and the answer stands. The
//! reader then costs one walk of stats instead of reading the tail of
//! sixteen transcripts. An answer is never kept longer than `KEPT_FOR`, nor
//! past the reset of a window it tells of, so one that expires with the
//! clock is read again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use super::usage::Usage;

/// The longest an answer is given again without being read.
pub const KEPT_FOR: Duration = Duration::from_secs(10 * 60);

/// A transcript as the disk tells it: where, when it was last written, and
/// how long it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub path: PathBuf,
    pub modified: SystemTime,
    pub len: u64,
}

impl Stamp {
    /// `path` as it stands now; none when it cannot be told.
    pub fn of(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        Some(Self {
            path: path.to_owned(),
            modified: meta.modified().ok()?,
            len: meta.len(),
        })
    }
}

/// Tells the newest transcript of an agent's home, or none when the agent
/// has nothing to compare and is always read.
pub type Stamper = fn(&Path) -> Option<Stamp>;

/// For an agent whose reader keeps its own cache or reads nothing worth
/// keeping.
pub fn unstamped(_: &Path) -> Option<Stamp> {
    None
}

#[derive(Default)]
pub struct Memo {
    kept: Mutex<HashMap<PathBuf, (Stamp, SystemTime, Usage)>>,
}

impl Memo {
    /// The answer for `home`: the last one when `stamp` is the one it was
    /// read under and is younger than `KEPT_FOR`, else what `read` finds.
    /// `read` runs without the lock held.
    pub fn answer(
        &self,
        home: &Path,
        now: SystemTime,
        stamp: Option<Stamp>,
        read: impl FnOnce() -> Usage,
    ) -> Usage {
        let Some(stamp) = stamp else {
            return read();
        };
        if let Some((kept, at, usage)) = self.kept.lock().ok().and_then(|k| k.get(home).cloned())
            && kept == stamp
            && now.duration_since(at).is_ok_and(|age| age < KEPT_FOR)
            && !usage.outdated_at(unix_seconds(now))
        {
            return usage;
        }
        let usage = read();
        if let Ok(mut kept) = self.kept.lock() {
            kept.insert(home.to_owned(), (stamp, now, usage.clone()));
        }
        usage
    }
}

fn unix_seconds(time: SystemTime) -> i64 {
    let since = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn stamp(len: u64) -> Option<Stamp> {
        Some(Stamp {
            path: "rollout-a.jsonl".into(),
            modified: SystemTime::UNIX_EPOCH,
            len,
        })
    }

    fn counting(memo: &Memo, home: &str, now: SystemTime, at: Option<Stamp>) -> (Usage, u32) {
        let reads = Cell::new(0);
        let usage = memo.answer(Path::new(home), now, at, || {
            reads.set(reads.get() + 1);
            Usage::Activity { recent_files: 1 }
        });
        (usage, reads.get())
    }

    #[test]
    fn the_same_stamp_is_answered_without_reading_until_the_answer_is_old() {
        let (memo, t0) = (
            Memo::default(),
            SystemTime::UNIX_EPOCH + Duration::from_secs(1000),
        );
        assert_eq!(counting(&memo, "/h", t0, stamp(5)).1, 1);
        assert_eq!(
            counting(&memo, "/h", t0 + Duration::from_secs(60), stamp(5)).1,
            0
        );
        let late = t0 + KEPT_FOR - Duration::from_secs(1);
        assert_eq!(counting(&memo, "/h", late, stamp(5)).1, 0);
        assert_eq!(counting(&memo, "/h", t0 + KEPT_FOR, stamp(5)).1, 1);
    }

    #[test]
    fn a_changed_stamp_reads_again_and_a_clock_gone_back_does_too() {
        let (memo, t0) = (
            Memo::default(),
            SystemTime::UNIX_EPOCH + Duration::from_secs(1000),
        );
        counting(&memo, "/h", t0, stamp(5));
        assert_eq!(counting(&memo, "/h", t0, stamp(6)).1, 1, "longer");
        let mut moved = stamp(6).unwrap();
        moved.modified += Duration::from_secs(1);
        assert_eq!(counting(&memo, "/h", t0, Some(moved)).1, 1, "written");
        let mut renamed = stamp(6).unwrap();
        renamed.path = "rollout-b.jsonl".into();
        assert_eq!(
            counting(&memo, "/h", t0, Some(renamed)).1,
            1,
            "another file"
        );
        let before = t0 - Duration::from_secs(10);
        assert_eq!(counting(&memo, "/h", before, stamp(6)).1, 1, "clock back");
    }

    fn resetting_at(resets: u64) -> Usage {
        Usage::Reported {
            observed: String::new(),
            windows: vec![crate::core::usage::Reported {
                name: "primary",
                percent: 100.0,
                minutes: Some(300),
                resets: Some(resets),
            }],
        }
    }

    #[test]
    fn an_answer_is_read_again_once_a_window_of_it_resets() {
        let (memo, t0) = (
            Memo::default(),
            SystemTime::UNIX_EPOCH + Duration::from_secs(1000),
        );
        let reads = Cell::new(0);
        let ask = |now| {
            memo.answer(Path::new("/h"), now, stamp(5), || {
                reads.set(reads.get() + 1);
                resetting_at(1002)
            });
        };
        ask(t0);
        ask(t0 + Duration::from_secs(1));
        assert_eq!(reads.get(), 1, "kept while the reset is ahead");
        ask(t0 + Duration::from_secs(3));
        assert_eq!(reads.get(), 2, "read again a second after the reset");
    }

    #[test]
    fn no_stamp_is_always_read_and_homes_are_kept_apart() {
        let (memo, t0) = (
            Memo::default(),
            SystemTime::UNIX_EPOCH + Duration::from_secs(1000),
        );
        assert_eq!(counting(&memo, "/h", t0, None).1, 1);
        assert_eq!(counting(&memo, "/h", t0, None).1, 1);
        counting(&memo, "/h", t0, stamp(5));
        assert_eq!(counting(&memo, "/other", t0, stamp(5)).1, 1);
        assert_eq!(counting(&memo, "/h", t0, stamp(5)).1, 0);
    }
}
