//! How much of a Claude account's five hours and week its profile used,
//! and when each resets. First as the account's server counts it, asked of
//! the profile's own Claude Code (`asked`), which prints the shares its
//! `/usage` shows (`said`); envai never reads its login. Where that cannot
//! be told, from the profile's own transcripts: what Claude Code writes into
//! one when it answers with a limit (which window, when it resets) is the
//! account's own word, and the tokens each message used are counted beside
//! it, as an estimate (`windows`).
//!
//! A question starts the whole of Claude Code and takes seconds, so what it
//! told is kept (`heard`) and given again, with the moment it was told. The
//! transcripts of a week can be gigabytes, so what was read of each is kept
//! too and only what was written since is read (`scan`), all in one file of
//! envai's cache (`store`); an estimate younger than `FRESH` is given again without reading.

mod asked;
mod heard;
mod said;
mod scan;
mod store;
pub mod windows;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime};

pub use asked::ClaudeCode;
pub use windows::{Limits, Window};

use crate::core::{talks, utc};
use store::Store;
pub use store::{forget, kept_at};

/// How long an estimate is given again as it is, and how often the dashboard
/// looks: it redraws four times a second.
pub const FRESH: Duration = Duration::from_secs(60);
/// How old what Claude told may be where a person looks at the limits.
pub const ASKED_AGAIN: Duration = Duration::from_secs(5 * 60);
/// The same where they are one line among many, which is not worth a wait.
pub const AT_A_GLANCE: Duration = Duration::from_secs(30 * 60);
/// What is kept of the past: a week, and a day for a five hours begun in it.
const KEPT: i64 = windows::WEEK + 24 * 60 * 60;

/// Tells a profile's windows as its account's server counts them.
pub trait Source {
    /// Whether anybody is signed in at `profile` whose windows could be told.
    fn has_account(&self, profile: &Path) -> bool;
    /// None where it cannot be told; the caller estimates then.
    fn limits(&self, profile: &Path, now: i64) -> Option<Limits>;
}

/// The profile's windows at `now`, kept in `cache_dir`: as Anthropic counts
/// them, asked of `source` where what it told is `again` old, else
/// estimated; none when neither can be told.
pub fn of(
    source: &dyn Source,
    profile: &Path,
    cache_dir: &Path,
    now: SystemTime,
    again: Duration,
) -> Option<Limits> {
    let now_secs = utc::unix_seconds(now);
    let mut store = Store::open(cache_dir, profile);
    if store.heard().is_due(now_secs, again) && source.has_account(profile) {
        store.hear(source.limits(profile, now_secs), now_secs);
    }
    let told = store.heard().standing(now_secs);
    let kept = told.or_else(|| store.fresh(now_secs));
    kept.or_else(|| estimated(&mut store, profile, now))
}

/// What Claude told last, while it stands, asking and reading nothing.
pub fn told(profile: &Path, cache_dir: &Path, now: SystemTime) -> Option<Limits> {
    let store = Store::open(cache_dir, profile);
    store.heard().standing(utc::unix_seconds(now))
}

/// The windows from the transcripts; none when the profile keeps none.
fn estimated(store: &mut Store, profile: &Path, now: SystemTime) -> Option<Limits> {
    let now_secs = utc::unix_seconds(now);
    let files = transcripts(profile, now)?;
    let since = now_secs - KEPT;
    store.keep_only(&files);
    let mut minutes: BTreeMap<i64, u64> = BTreeMap::new();
    let mut hits = Vec::new();
    for file in &files {
        let scanned = store.scanned(file);
        if scanned.read_on(Path::new(file)).is_err() {
            continue;
        }
        scanned.forget_before(since);
        for (minute, tokens) in &scanned.minutes {
            *minutes.entry(*minute).or_default() += tokens;
        }
        hits.extend(scanned.hits.iter().copied());
    }
    let limits = windows::limits(&minutes, &hits, now_secs);
    store.save(limits, now_secs);
    Some(limits)
}

/// The profile's transcripts and its subagents' written within what is
/// kept; none when it has no folder of transcripts.
fn transcripts(profile: &Path, now: SystemTime) -> Option<Vec<String>> {
    let projects = std::fs::read_dir(profile.join(talks::KEPT_IN)).ok()?;
    let since = now - Duration::from_secs(KEPT as u64);
    let mut files: Vec<String> = projects
        .flatten()
        .filter(|project| project.file_type().is_ok_and(|kind| kind.is_dir()))
        .flat_map(|project| talks::project_files(&project.path(), true))
        .filter(|(_, written)| *written >= since)
        .filter_map(|(path, _)| path.to_str().map(str::to_owned))
        .collect();
    files.sort();
    Some(files)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    const NOW: u64 = 1_797_593_000;
    const SECOND: Duration = Duration::from_secs(1);

    /// A profile whose Claude answers `said`, and how often it was asked.
    struct Told {
        said: RefCell<Option<Limits>>,
        signed_in: Cell<bool>,
        /// How old what it says is by then, in seconds.
        behind: Cell<i64>,
        asked: Cell<usize>,
        dir: tempfile::TempDir,
    }

    impl Told {
        fn new(said: Option<Limits>) -> Self {
            Self {
                said: RefCell::new(said),
                signed_in: Cell::new(true),
                behind: Cell::new(0),
                asked: Cell::new(0),
                dir: tempfile::tempdir().unwrap(),
            }
        }

        fn profile(&self) -> std::path::PathBuf {
            self.dir.path().join("p")
        }

        /// The windows `after` that long, asked again where they are `again`
        /// old, and how often Claude was asked by then.
        fn within(&self, after: Duration, again: Duration) -> (Option<Limits>, usize) {
            let found = of(self, &self.profile(), &self.cache(), at(after), again);
            (found, self.asked.get())
        }

        fn at(&self, after: Duration) -> (Option<Limits>, usize) {
            self.within(after, ASKED_AGAIN)
        }

        fn told(&self, after: Duration) -> Option<Limits> {
            told(&self.profile(), &self.cache(), at(after))
        }

        fn cache(&self) -> std::path::PathBuf {
            self.dir.path().join("c")
        }
    }

    impl Source for Told {
        fn has_account(&self, _: &Path) -> bool {
            self.signed_in.get()
        }

        fn limits(&self, _: &Path, now: i64) -> Option<Limits> {
            self.asked.set(self.asked.get() + 1);
            let said = *self.said.borrow();
            said.map(|said| Limits {
                observed: Some(now - self.behind.get()),
                ..said
            })
        }
    }

    fn at(after: Duration) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(NOW) + after
    }

    fn secs(after: Duration) -> i64 {
        utc::unix_seconds(at(after))
    }

    fn reported(five: u8, resets_after: Option<Duration>) -> Limits {
        let window = |share, resets| Window {
            reported: Some(share),
            resets,
            ..Window::default()
        };
        Limits {
            five_hours: window(five, resets_after.map(secs)),
            week: window(50, None),
            observed: None,
        }
    }

    /// What was told `after` that long.
    fn observed(limits: Limits, after: Duration) -> Option<Limits> {
        Some(Limits {
            observed: Some(secs(after)),
            ..limits
        })
    }

    #[test]
    fn what_claude_told_is_given_again_with_its_time_until_it_is_old() {
        let first = reported(35, None);
        let told = Told::new(Some(first));
        let given = observed(first, Duration::ZERO);
        assert_eq!(told.told(Duration::ZERO), None, "never asked");
        assert_eq!(told.at(Duration::ZERO), (given, 1), "with no transcripts");
        assert_eq!(told.at(ASKED_AGAIN - SECOND), (given, 1), "kept");
        assert_eq!(told.within(ASKED_AGAIN, AT_A_GLANCE), (given, 1), "a list");
        assert_eq!(told.told(ASKED_AGAIN), given, "never asks");
        assert_eq!(told.asked.get(), 1);
        let second = reported(36, None);
        told.said.replace(Some(second));
        let given = observed(second, ASKED_AGAIN);
        assert_eq!(told.at(ASKED_AGAIN), (given, 2), "asked again");
    }

    #[test]
    fn a_window_that_reset_is_asked_of_once_and_its_share_is_not_given_again() {
        let minute = 60 * SECOND;
        let told = Told::new(Some(reported(90, Some(minute))));
        std::fs::create_dir_all(told.profile().join(talks::KEPT_IN)).unwrap();
        told.at(Duration::ZERO);
        assert!(told.at(minute - SECOND).0.unwrap().is_reported());
        assert_eq!(told.asked.get(), 1, "kept while the reset is ahead");
        told.said.replace(None);
        let (estimate, asked) = told.at(minute);
        assert_eq!((estimate, asked), (Some(Limits::default()), 2));
        assert_eq!(told.told(minute), None);
        assert_eq!(told.at(minute + SECOND).1, 2, "not at every look");
    }

    #[test]
    fn what_claude_told_stands_while_it_does_not_answer_but_not_for_ever() {
        let first = reported(35, None);
        let told = Told::new(Some(first));
        told.at(Duration::ZERO);
        told.said.replace(None);
        let given = observed(first, Duration::ZERO);
        assert_eq!(told.at(ASKED_AGAIN), (given, 2), "with its own time");
        let paused = ASKED_AGAIN + Duration::from_secs(10 * 60);
        assert_eq!(told.at(paused - SECOND), (given, 2), "left alone");
        assert_eq!(told.at(paused), (given, 3), "tried again");
        let old = Duration::from_secs(windows::FIVE_HOURS as u64);
        assert_eq!(told.at(old - SECOND).0, given);
        assert_eq!(told.at(old).0, None, "another five hours by then");
    }

    #[test]
    fn a_claude_that_tells_nothing_is_left_alone_for_a_while_and_the_transcripts_are_estimated() {
        let silent = Told::new(None);
        assert_eq!(silent.at(Duration::ZERO), (None, 1), "nor are there any");
        std::fs::create_dir_all(silent.profile().join(talks::KEPT_IN)).unwrap();
        let (estimate, asked) = silent.at(ASKED_AGAIN);
        assert_eq!((estimate, asked), (Some(Limits::default()), 1));
        assert!(!estimate.unwrap().is_reported());
    }

    #[test]
    fn an_answer_claude_had_before_is_given_as_old_as_it_is() {
        let first = reported(35, None);
        let told = Told::new(Some(first));
        told.behind.set(600);
        let mut given = first;
        given.observed = Some(secs(Duration::ZERO) - 600);
        assert_eq!(told.at(Duration::ZERO), (Some(given), 1));
        assert_eq!(told.at(ASKED_AGAIN - SECOND), (Some(given), 1), "kept");
        told.behind.set(windows::FIVE_HOURS);
        assert_eq!(told.at(ASKED_AGAIN), (None, 2), "too old to stand");
        assert_eq!(told.at(ASKED_AGAIN + SECOND).1, 2);
    }

    #[test]
    fn nobody_signed_in_is_not_asked_of_and_a_sign_in_is_seen_at_once() {
        let told = Told::new(Some(reported(35, None)));
        told.signed_in.set(false);
        assert_eq!(told.at(Duration::ZERO), (None, 0));
        told.signed_in.set(true);
        assert_eq!(told.at(SECOND).1, 1);
    }

    #[test]
    fn what_a_clock_set_ahead_kept_is_not_used() {
        let told = Told::new(Some(reported(35, None)));
        told.at(30 * SECOND);
        assert_eq!(told.told(Duration::ZERO), None);
        told.at(Duration::ZERO);
        assert_eq!(told.asked.get(), 2);
    }

    #[test]
    fn limits_are_outdated_once_either_window_resets() {
        let now = 1_000;
        let resetting = |resets| Window {
            resets,
            ..Window::default()
        };
        let both = |five, week| Limits {
            five_hours: resetting(five),
            week: resetting(week),
            observed: None,
        };
        assert!(!both(None, None).outdated_at(now), "nothing said of resets");
        assert!(!both(Some(now + 1), Some(now + 9)).outdated_at(now));
        assert!(
            both(Some(now), None).outdated_at(now),
            "at the second itself"
        );
        assert!(both(Some(now - 1), Some(now + 9)).outdated_at(now));
        assert!(
            both(Some(now + 9), Some(now - 1)).outdated_at(now),
            "the week"
        );
    }
}
