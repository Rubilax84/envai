//! The most a judge is asked in a day, whoever asks: the starts, the watch
//! and `envai scan --judge` count in one store, so that no number of
//! files, runs or agents spends a person's whole allowance. An allowance is
//! an account's, so each account has a ceiling of its own, in questions and
//! in what they carry, and one spent leaves the others free. A question
//! is counted before it is asked and the lock let go at once: the model
//! answers with nothing held, and one that fails still counts.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::store;
use crate::core::fsutil::Locked;

/// The questions asked, by whom they were paid for.
const CALLS: &str = "judge-spent.json";
const LOCK: &str = "judge-calls.lock";

/// The most questions of one account within `WINDOW`: a first run over a
/// large profile fits in it.
pub const MOST: usize = 300;
/// The most its questions carry within `WINDOW`, in MB and in bytes.
const MOST_MB: usize = 10;
pub const MOST_BYTES: usize = MOST_MB * 1024 * 1024;
/// How long a question counts.
pub const WINDOW: Duration = Duration::from_secs(24 * 60 * 60);

/// How long another run's count is waited for: it takes milliseconds, and
/// a start must not hang on one that does not let go.
const WAIT: Duration = Duration::from_secs(2);

/// A question asked.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Asked {
    /// In seconds since 1970.
    at: u64,
    bytes: usize,
    /// Whose allowance it was asked on (`Model::payer`).
    payer: String,
}

/// The questions one run asks on one account.
pub struct Calls<'a> {
    config_dir: &'a Path,
    payer: String,
    refused: Mutex<Option<String>>,
}

impl<'a> Calls<'a> {
    pub fn new(config_dir: &'a Path, payer: String) -> Self {
        Self {
            config_dir,
            payer,
            refused: Mutex::new(None),
        }
    }

    /// Whether one more, of `bytes`, may be asked, counted if so. Where it
    /// cannot be counted it may not: a store that cannot be written is no
    /// way past the ceiling.
    pub fn take(&self, bytes: usize) -> bool {
        let why = match reserve(self.config_dir, &self.payer, bytes, SystemTime::now()) {
            Ok(None) => return true,
            Ok(Some(why)) => why,
            Err(error) => format!("the questions asked cannot be counted: {error:#}"),
        };
        let mut refused = self.refused.lock().unwrap_or_else(|held| held.into_inner());
        *refused = Some(why);
        false
    }

    /// Why one was refused, where any was.
    pub fn refused(&self) -> Option<String> {
        let refused = self.refused.lock().unwrap_or_else(|held| held.into_inner());
        refused.clone()
    }
}

/// One more question of `payer`'s counted at `now`; why not, where it would
/// go past the ceiling.
fn reserve(
    config_dir: &Path,
    payer: &str,
    bytes: usize,
    now: SystemTime,
) -> Result<Option<String>> {
    let _held = held(config_dir)?;
    let now = now.duration_since(UNIX_EPOCH)?.as_secs();
    let mut calls: Vec<Asked> = store::read(config_dir, CALLS)?.unwrap_or_default();
    // One later than now was counted before the clock was set back: it
    // counts from now, not until the clock is there again.
    for call in &mut calls {
        call.at = call.at.min(now);
    }
    calls.retain(|call| now - call.at < WINDOW.as_secs());
    let full = full(calls.iter().filter(|call| call.payer == payer), bytes);
    if full.is_none() {
        calls.push(Asked {
            at: now,
            bytes,
            payer: payer.to_owned(),
        });
    }
    store::save(config_dir, CALLS, &calls)?;
    Ok(full)
}

/// Which ceiling one more question of `bytes` would go past, after `own`.
fn full<'a>(own: impl Iterator<Item = &'a Asked>, bytes: usize) -> Option<String> {
    let (count, sent) = own.fold((0, 0usize), |(count, sent), call| {
        (count + 1, sent.saturating_add(call.bytes))
    });
    if count >= MOST {
        return Some(format!(
            "a judge is asked at most {MOST} questions in 24 hours on one account"
        ));
    }
    (sent.saturating_add(bytes) > MOST_BYTES)
        .then(|| format!("a judge is sent at most {MOST_MB} MB in 24 hours on one account"))
}

fn held(config_dir: &Path) -> Result<Locked> {
    store::lock(config_dir, LOCK, WAIT)?.context("another run holds the count")
}

/// `MOST` questions of `payer`'s counted as asked at `at`.
#[cfg(test)]
pub fn spend_all(config_dir: &Path, payer: &str, at: SystemTime) {
    let call = Asked {
        at: at.duration_since(UNIX_EPOCH).unwrap().as_secs(),
        bytes: 1,
        payer: payer.to_owned(),
    };
    store::save(config_dir, CALLS, &vec![call; MOST]).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(60 * 60);

    /// Whether a question of `bytes` of `payer`'s was counted at `now`.
    fn counted(dir: &Path, payer: &str, bytes: usize, now: SystemTime) -> bool {
        reserve(dir, payer, bytes, now).unwrap().is_none()
    }

    #[test]
    fn at_the_ceiling_none_is_asked_until_one_is_a_day_old() {
        let dir = tempfile::tempdir().unwrap();
        let start = UNIX_EPOCH + HOUR * 1000;
        for at in 0..MOST {
            assert!(counted(dir.path(), "a", 1, start), "{at}");
        }
        let why = reserve(dir.path(), "a", 1, start).unwrap().unwrap();
        assert!(why.contains("at most 300 questions"), "{why}");
        let before = start + WINDOW - Duration::from_secs(1);
        assert!(!counted(dir.path(), "a", 1, before));
        assert!(counted(dir.path(), "a", 1, start + WINDOW));
        let kept: Vec<Asked> = store::load(dir.path(), CALLS);
        assert_eq!(kept.len(), 1, "the old ones are forgotten");
    }

    #[test]
    fn what_questions_carry_has_a_ceiling_too() {
        let dir = tempfile::tempdir().unwrap();
        let start = UNIX_EPOCH + HOUR * 1000;
        assert!(counted(dir.path(), "a", MOST_BYTES - 10, start));
        let why = reserve(dir.path(), "a", 11, start).unwrap().unwrap();
        assert!(why.contains("at most 10 MB"), "{why}");
        // One refused is not counted: what still fits is asked.
        assert!(counted(dir.path(), "a", 10, start));
        assert!(!counted(dir.path(), "a", 1, start));
        assert!(counted(dir.path(), "a", 1, start + WINDOW));
    }

    #[test]
    fn one_account_spent_leaves_another_free() {
        let dir = tempfile::tempdir().unwrap();
        let now = UNIX_EPOCH + HOUR * 1000;
        spend_all(dir.path(), "a", now);
        assert!(!counted(dir.path(), "a", 1, now));
        assert!(counted(dir.path(), "b", MOST_BYTES, now));
        assert!(!counted(dir.path(), "b", 1, now));
        assert!(!counted(dir.path(), "a", 1, now), "a's are still counted");
    }

    #[test]
    fn a_clock_set_back_neither_frees_the_ceiling_nor_shuts_it_for_longer() {
        let dir = tempfile::tempdir().unwrap();
        let now = UNIX_EPOCH + HOUR * 1000;
        spend_all(dir.path(), "a", now + HOUR * 9000);
        assert!(!counted(dir.path(), "a", 1, now));
        assert!(counted(dir.path(), "a", 1, now + WINDOW));
    }

    #[test]
    fn runs_side_by_side_share_one_ceiling() {
        let dir = tempfile::tempdir().unwrap();
        let runs = 6;
        let each = MOST / runs + 10;
        let taken: usize = std::thread::scope(|scope| {
            let run = || {
                let calls = Calls::new(dir.path(), "a".into());
                (0..each).filter(|_| calls.take(1)).count()
            };
            let all: Vec<_> = (0..runs).map(|_| scope.spawn(run)).collect();
            all.into_iter().map(|run| run.join().unwrap()).sum()
        });
        assert_eq!(taken, MOST);
    }

    #[test]
    fn a_count_that_cannot_be_read_is_not_taken_for_none() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Calls::new(dir.path(), "a".into()).take(1));
        for spoilt in ["[{", "{}", ""] {
            std::fs::write(store::file(dir.path(), CALLS), spoilt).unwrap();
            let calls = Calls::new(dir.path(), "a".into());
            assert!(!calls.take(1), "{spoilt}");
            assert!(calls.refused().unwrap().contains("judge-spent.json"));
            let left = std::fs::read_to_string(store::file(dir.path(), CALLS));
            assert_eq!(left.unwrap(), spoilt);
        }
        std::fs::remove_file(store::file(dir.path(), CALLS)).unwrap();
        assert!(Calls::new(dir.path(), "a".into()).take(1));
    }

    #[test]
    fn what_cannot_be_counted_is_not_asked_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let calls = Calls::new(dir.path(), "a".into());
        assert!(calls.take(1));
        assert_eq!(calls.refused(), None);

        let other = held(dir.path()).unwrap();
        assert!(!calls.take(1));
        assert!(calls.refused().unwrap().contains("another run holds"));
        drop(other);

        std::fs::remove_file(store::file(dir.path(), CALLS)).unwrap();
        std::fs::create_dir(store::file(dir.path(), CALLS)).unwrap();
        let calls = Calls::new(dir.path(), "a".into());
        assert!(!calls.take(1));
        assert!(calls.refused().unwrap().contains("cannot be counted"));
    }
}
