//! How much of a Claude account's five hours and week its profile used,
//! and when each resets, from the profile's own transcripts: the one local
//! source of it. Claude Code's `/usage` asks an endpoint nobody documents,
//! with the login's token, and envai never reads a token; what Claude Code
//! writes into a transcript when it answers with a limit (which window,
//! when it resets) is the account's own word, and the tokens each message
//! used are counted beside it, as an estimate (`windows`).
//!
//! The transcripts of a week can be gigabytes, so what was read of each is
//! kept in envai's cache (`store`) and only what was written since is read
//! (`scan`); an answer younger than `FRESH` is given again without reading.

mod scan;
mod store;
pub mod windows;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime};

pub use windows::{Limits, Window};

use crate::core::talks;
use store::Store;

/// How long an answer is given again as it is: a dashboard redraws four
/// times a second and asks once a minute.
pub const FRESH: Duration = Duration::from_secs(60);
/// What is kept of the past: a week, and a day for a five hours begun in it.
const KEPT: i64 = windows::WEEK + 24 * 60 * 60;

/// The profile's windows at `now`, kept in `cache_dir`; none when the
/// profile keeps no transcripts at all.
pub fn of(profile: &Path, cache_dir: &Path, now: SystemTime) -> Option<Limits> {
    let now_secs = seconds(now);
    let mut store = Store::open(cache_dir, profile);
    if let Some(fresh) = store.fresh(now_secs, FRESH) {
        return Some(fresh);
    }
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
