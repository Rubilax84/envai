//! How much of a Claude account's five hours and week its profile used,
//! and when each resets. First as the account's server counts it, asked
//! with the profile's login (`server`): the share Claude Code's `/usage`
//! and status line show. Where that cannot be told, from the profile's own
//! transcripts: what Claude Code writes into one when it answers with a
//! limit (which window, when it resets) is the account's own word, and the
//! tokens each message used are counted beside it, as an estimate
//! (`windows`).
//!
//! The transcripts of a week can be gigabytes, so what was read of each is
//! kept in envai's cache (`store`) and only what was written since is read
//! (`scan`); an answer younger than `FRESH` is given again without reading.

mod scan;
pub mod server;
mod store;
pub mod windows;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime};

pub use windows::{Limits, Window};

use crate::core::talks;
use server::Server;
use store::Store;

/// How long an answer is given again as it is: a dashboard redraws four
/// times a second and asks once a minute.
pub const FRESH: Duration = Duration::from_secs(60);
/// What is kept of the past: a week, and a day for a five hours begun in it.
const KEPT: i64 = windows::WEEK + 24 * 60 * 60;

/// The profile's windows at `now`, kept in `cache_dir`: as Anthropic counts
/// them, else estimated; none when neither can be told.
pub fn of(profile: &Path, cache_dir: &Path, now: SystemTime) -> Option<Limits> {
    of_asking(&server::Anthropic, profile, cache_dir, now)
}

fn of_asking(
    server: &dyn Server,
    profile: &Path,
    cache_dir: &Path,
    now: SystemTime,
) -> Option<Limits> {
    let now_secs = seconds(now);
    let mut store = Store::open(cache_dir, profile);
    if let Some(fresh) = store.fresh(now_secs, FRESH) {
        return Some(fresh);
    }
    if let Some(told) = server.limits(profile, now_secs) {
        store.save(told, now_secs);
        return Some(told);
    }
    estimated(&mut store, profile, now)
}

/// The windows from the transcripts; none when the profile keeps none.
fn estimated(store: &mut Store, profile: &Path, now: SystemTime) -> Option<Limits> {
    let now_secs = seconds(now);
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

fn seconds(time: SystemTime) -> i64 {
    let since = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    const NOW: u64 = 1_797_593_000;

    /// Answers `said` and counts how often it was asked.
    struct Told {
        said: Option<Limits>,
        asked: AtomicUsize,
    }

    impl Told {
        fn new(said: Option<Limits>) -> Self {
            Self {
                said,
                asked: AtomicUsize::new(0),
            }
        }

        fn asked(&self) -> usize {
            self.asked.load(Ordering::SeqCst)
        }
    }

    impl Server for Told {
        fn limits(&self, _: &Path, _: i64) -> Option<Limits> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            self.said
        }
    }

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn reported(five: u8, week: u8) -> Limits {
        let window = |share| Window {
            reported: Some(share),
            ..Window::default()
        };
        Limits {
            five_hours: window(five),
            week: window(week),
        }
    }

    #[test]
    fn what_the_server_says_is_the_answer_and_is_kept_for_a_minute() {
        let dir = tempfile::tempdir().unwrap();
        let (profile, cache) = (dir.path().join("p"), dir.path().join("c"));
        let server = Told::new(Some(reported(35, 50)));
        let first = of_asking(&server, &profile, &cache, at(NOW));
        assert_eq!(first, Some(reported(35, 50)), "even with no transcripts");
        let again = of_asking(&server, &profile, &cache, at(NOW + 59));
        assert_eq!((again, server.asked()), (first, 1), "not asked again");
        of_asking(&server, &profile, &cache, at(NOW + 60));
        assert_eq!(server.asked(), 2, "asked once the answer is stale");
    }

    fn reached_until(resets: i64) -> Limits {
        let mut limits = reported(100, 40);
        limits.five_hours.reached = true;
        limits.five_hours.resets = Some(resets);
        limits
    }

    #[test]
    fn a_kept_answer_is_not_used_once_a_window_of_it_has_reset() {
        let dir = tempfile::tempdir().unwrap();
        let (profile, cache) = (dir.path().join("p"), dir.path().join("c"));
        let resets = i64::try_from(NOW).unwrap() + 2;
        let server = Told::new(Some(reached_until(resets)));
        of_asking(&server, &profile, &cache, at(NOW + 1));
        of_asking(&server, &profile, &cache, at(NOW + 1));
        assert_eq!(server.asked(), 1, "kept while the reset is ahead");
        of_asking(&server, &profile, &cache, at(NOW + 3));
        assert_eq!(server.asked(), 2, "asked again a second after the reset");
    }

    #[test]
    fn a_kept_answer_from_a_clock_set_ahead_is_not_used() {
        let dir = tempfile::tempdir().unwrap();
        let (profile, cache) = (dir.path().join("p"), dir.path().join("c"));
        let server = Told::new(Some(reported(35, 50)));
        of_asking(&server, &profile, &cache, at(NOW + 30));
        of_asking(&server, &profile, &cache, at(NOW));
        assert_eq!(server.asked(), 2);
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

    #[test]
    fn where_the_server_cannot_tell_the_transcripts_are_estimated() {
        let dir = tempfile::tempdir().unwrap();
        let (profile, cache) = (dir.path().join("p"), dir.path().join("c"));
        let silent = Told::new(None);
        assert_eq!(of_asking(&silent, &profile, &cache, at(NOW)), None);
        std::fs::create_dir_all(profile.join(talks::KEPT_IN)).unwrap();
        let estimate = of_asking(&silent, &profile, &cache, at(NOW + 120)).unwrap();
        assert!(!estimate.is_reported());
        assert_eq!(estimate, Limits::default());
        assert_eq!(silent.asked(), 2);
    }
}
