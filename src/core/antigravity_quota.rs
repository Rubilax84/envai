//! How much of its limits an Antigravity account used: what `agy usage`
//! answers (`asked`), the only place they can be read. A question starts the
//! whole of `agy` and takes a few seconds, so the answer is kept in envai's
//! cache (`store`) and given again for `FRESH`, or until a window of it
//! resets. Where `agy` does not answer, the last answer stands with the
//! moment it was given, and `agy` is not asked again any sooner.

mod asked;
mod store;

use std::path::Path;
use std::time::{Duration, SystemTime};

use super::usage::{Reported, Usage};
use super::{antigravity, utc};
use store::{Answer, Store};

/// How long an answer is given again without asking.
pub const FRESH: Duration = Duration::from_secs(5 * 60);
/// The longest an answer stands while no newer one can be had.
const STANDS: i64 = 7 * 24 * 60 * 60;

/// Tells every window of the account's limits.
trait Source {
    /// None where they cannot be told.
    fn windows(&self, profile: &Path) -> Option<Vec<Reported>>;
}

/// The limits of the account signed in at `profile`; none when nobody is, or
/// when they were never told. `agy` is not started where nobody is signed
/// in: it could ask the person to.
pub fn of(profile: &Path, cache_dir: &Path, now: SystemTime) -> Option<Usage> {
    antigravity::has_token(profile)
        .then(|| of_asking(&asked::Agy, profile, cache_dir, now))
        .flatten()
}

fn of_asking(
    source: &dyn Source,
    profile: &Path,
    cache_dir: &Path,
    now: SystemTime,
) -> Option<Usage> {
    let now = utc::unix_seconds(now);
    let mut store = Store::open(cache_dir, profile);
    if store.is_due(now, FRESH) {
        let windows = source.windows(profile);
        store.save(
            windows.map(|windows| Answer {
                given: now,
                windows,
            }),
            now,
        );
    }
    reported(store.answer()?, now)
}

/// The windows of `answer` that have not reset since; none when it is too
/// old or none are left.
fn reported(answer: &Answer, now: i64) -> Option<Usage> {
    if now - answer.given >= STANDS {
        return None;
    }
    let windows: Vec<_> = answer
        .windows
        .iter()
        .filter(|window| !window.has_reset_at(now))
        .cloned()
        .collect();
    let given = SystemTime::UNIX_EPOCH + Duration::from_secs(answer.given.max(0).unsigned_abs());
    (!windows.is_empty()).then(|| Usage::Reported {
        observed: utc::written(given),
        windows,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;

    use super::*;

    const NOW: u64 = 1_797_593_000;

    struct Told {
        said: RefCell<Option<Vec<Reported>>>,
        asked: Cell<usize>,
        cache: tempfile::TempDir,
    }

    impl Told {
        fn new(said: Option<Vec<Reported>>) -> Self {
            Self {
                said: RefCell::new(said),
                asked: Cell::new(0),
                cache: tempfile::tempdir().unwrap(),
            }
        }

        /// The shares told `after` seconds, and how often `agy` was asked.
        fn at(&self, after: u64) -> (Vec<f64>, usize) {
            let usage = self.usage(after);
            let shares = match usage {
                Some(Usage::Reported { windows, .. }) => {
                    windows.iter().map(|window| window.percent).collect()
                }
                None => Vec::new(),
                other => panic!("{other:?}"),
            };
            (shares, self.asked.get())
        }

        fn usage(&self, after: u64) -> Option<Usage> {
            let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW + after);
            of_asking(self, &PathBuf::from("/home/agy"), self.cache.path(), now)
        }
    }

    impl Source for Told {
        fn windows(&self, _: &Path) -> Option<Vec<Reported>> {
            self.asked.set(self.asked.get() + 1);
            self.said.borrow().clone()
        }
    }

    fn window(percent: f64, resets: Option<u64>) -> Reported {
        Reported {
            group: Some("Gemini".into()),
            name: "5h".into(),
            percent,
            minutes: Some(300),
            resets: resets.map(|after| NOW + after),
        }
    }

    #[test]
    fn an_answer_is_given_again_until_it_is_five_minutes_old() {
        let told = Told::new(Some(vec![window(10.0, Some(9_000))]));
        assert_eq!(told.at(0), (vec![10.0], 1));
        told.said.replace(Some(vec![window(20.0, Some(9_000))]));
        assert_eq!(told.at(299), (vec![10.0], 1), "kept");
        assert_eq!(told.at(300), (vec![20.0], 2), "asked again");
    }

    #[test]
    fn a_window_that_reset_is_left_out_and_asked_of_once() {
        let told = Told::new(Some(vec![window(90.0, Some(60)), window(40.0, None)]));
        assert_eq!(told.at(0), (vec![90.0, 40.0], 1));
        assert_eq!(told.at(59), (vec![90.0, 40.0], 1));
        told.said.replace(None);
        assert_eq!(told.at(60), (vec![40.0], 2), "its reset passed");
        assert_eq!(told.at(61), (vec![40.0], 2), "not asked at every look");
    }

    #[test]
    fn the_last_answer_stands_with_its_own_time_while_agy_does_not_answer() {
        let told = Told::new(Some(vec![window(10.0, None)]));
        told.at(0);
        told.said.replace(None);
        let Some(Usage::Reported { observed, .. }) = told.usage(300) else {
            panic!("it stands");
        };
        let given = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW);
        assert_eq!(observed, utc::written(given), "not the time of the refusal");
        assert_eq!(told.at(301).1, 2, "a refusal is not asked again at once");
        let week = STANDS as u64;
        assert_eq!(told.at(week - 1).0, [10.0]);
        assert!(told.at(week).0.is_empty(), "a week old is no answer");
    }

    #[test]
    fn nothing_is_told_where_agy_never_answered() {
        let told = Told::new(None);
        assert_eq!(told.at(0), (Vec::new(), 1));
        assert_eq!(told.at(10), (Vec::new(), 1));
    }

    #[test]
    fn nobody_signed_in_has_no_limits_even_where_some_are_kept() {
        let told = Told::new(Some(vec![window(10.0, None)]));
        let profile = tempfile::tempdir().unwrap();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW);
        let kept = of_asking(&told, profile.path(), told.cache.path(), now);
        assert!(kept.is_some());
        assert!(of(profile.path(), told.cache.path(), now).is_none());
        std::fs::write(profile.path().join(antigravity::TOKEN_FILE), "x").unwrap();
        assert!(of(profile.path(), told.cache.path(), now).is_some());
    }
}
