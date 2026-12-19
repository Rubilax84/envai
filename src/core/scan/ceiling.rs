//! The most questions a judge is asked in a day, whoever asks: the starts,
//! the watch and `envai scan --judge` count in one store, so that no number
//! of files, runs or agents spends a person's whole allowance. A question
//! is counted before it is asked and the lock let go at once: the model
//! answers with nothing held, and one that fails still counts.

use std::fs::{File, TryLockError};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};

use super::store;
use crate::core::fsutil::{lock_file, private_dir};

/// When each question was asked, in seconds since 1970.
const CALLS: &str = "judge-calls.json";
const LOCK: &str = "judge-calls.lock";

/// The most questions within `WINDOW`: a first run over a large profile
/// fits in it.
pub const MOST: usize = 300;
/// How long a question counts.
pub const WINDOW: Duration = Duration::from_secs(24 * 60 * 60);

/// How long another run's count is waited for: it takes milliseconds, and
/// a start must not hang on one that does not let go.
const WAIT: Duration = Duration::from_secs(2);
const STEP: Duration = Duration::from_millis(5);

/// The questions one run asks.
pub struct Calls<'a> {
    config_dir: &'a Path,
    refused: Mutex<Option<String>>,
}

impl<'a> Calls<'a> {
    pub fn new(config_dir: &'a Path) -> Self {
        Self {
            config_dir,
            refused: Mutex::new(None),
        }
    }

    /// Whether one more may be asked, counted if so. Where it cannot be
    /// counted it may not: a store that cannot be written is no way past
    /// the ceiling.
    pub fn take(&self) -> bool {
        let why = match reserve(self.config_dir, SystemTime::now()) {
            Ok(true) => return true,
            Ok(false) => format!("a judge is asked at most {MOST} questions in 24 hours"),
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

/// One more question counted at `now`, unless `MOST` were within `WINDOW`.
fn reserve(config_dir: &Path, now: SystemTime) -> Result<bool> {
    let _held = held(config_dir)?;
    let now = now.duration_since(UNIX_EPOCH)?.as_secs();
    let mut calls: Vec<u64> = store::load(config_dir, CALLS);
    // One later than now was counted before the clock was set back: it
    // counts from now, not until the clock is there again.
    for at in &mut calls {
        *at = (*at).min(now);
    }
    calls.retain(|at| now - at < WINDOW.as_secs());
    let free = calls.len() < MOST;
    if free {
        calls.push(now);
    }
    store::save(config_dir, CALLS, &calls)?;
    Ok(free)
}

fn held(config_dir: &Path) -> Result<File> {
    let path = store::file(config_dir, LOCK);
    if let Some(dir) = path.parent() {
        private_dir(dir)?;
    }
    let file = lock_file(&path)?;
    let until = Instant::now() + WAIT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::Error(error)) => return Err(error.into()),
            Err(TryLockError::WouldBlock) if Instant::now() >= until => {
                bail!("another run holds the count")
            }
            Err(TryLockError::WouldBlock) => std::thread::sleep(STEP),
        }
    }
}

/// `MOST` questions counted as asked at `at`.
#[cfg(test)]
pub fn spend_all(config_dir: &Path, at: SystemTime) {
    let at = at.duration_since(UNIX_EPOCH).unwrap().as_secs();
    store::save(config_dir, CALLS, &vec![at; MOST]).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(60 * 60);

    #[test]
    fn at_the_ceiling_none_is_asked_until_one_is_a_day_old() {
        let dir = tempfile::tempdir().unwrap();
        let start = UNIX_EPOCH + HOUR * 1000;
        for at in 0..MOST {
            assert!(reserve(dir.path(), start).unwrap(), "{at}");
        }
        assert!(!reserve(dir.path(), start).unwrap());
        let before = start + WINDOW - Duration::from_secs(1);
        assert!(!reserve(dir.path(), before).unwrap());
        assert!(reserve(dir.path(), start + WINDOW).unwrap());
        let kept: Vec<u64> = store::load(dir.path(), CALLS);
        assert_eq!(kept.len(), 1, "the old ones are forgotten");
    }

    #[test]
    fn a_clock_set_back_neither_frees_the_ceiling_nor_shuts_it_for_longer() {
        let dir = tempfile::tempdir().unwrap();
        let now = UNIX_EPOCH + HOUR * 1000;
        spend_all(dir.path(), now + HOUR * 9000);
        assert!(!reserve(dir.path(), now).unwrap());
        assert!(reserve(dir.path(), now + WINDOW).unwrap());
    }

    #[test]
    fn runs_side_by_side_share_one_ceiling() {
        let dir = tempfile::tempdir().unwrap();
        let runs = 6;
        let each = MOST / runs + 10;
        let taken: usize = std::thread::scope(|scope| {
            let run = || {
                let calls = Calls::new(dir.path());
                (0..each).filter(|_| calls.take()).count()
            };
            let all: Vec<_> = (0..runs).map(|_| scope.spawn(run)).collect();
            all.into_iter().map(|run| run.join().unwrap()).sum()
        });
        assert_eq!(taken, MOST);
    }

    #[test]
    fn what_cannot_be_counted_is_not_asked_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let calls = Calls::new(dir.path());
        assert!(calls.take());
        assert_eq!(calls.refused(), None);

        let other = held(dir.path()).unwrap();
        assert!(!calls.take());
        assert!(calls.refused().unwrap().contains("another run holds"));
        drop(other);

        std::fs::remove_file(store::file(dir.path(), CALLS)).unwrap();
        std::fs::create_dir(store::file(dir.path(), CALLS)).unwrap();
        let calls = Calls::new(dir.path());
        assert!(!calls.take());
        assert!(calls.refused().unwrap().contains("cannot be counted"));
    }
}
