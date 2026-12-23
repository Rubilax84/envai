//! One run at a time: a run takes the lock or leaves at once. The system
//! lets it go when the run ends, however it ends, so none is left stale.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};

use crate::core::fsutil::Locked;
use crate::core::scan::store;

const FILE: &str = "watch.lock";

/// The lock, held while it lives.
pub struct Held(#[allow(dead_code)] Locked);

/// The lock, waited for up to `most`: what a person asks for waits for a
/// run to end rather than changing what it moves.
pub fn wait(config_dir: &Path, most: Duration) -> Result<Held> {
    Ok(Held(store::lock(config_dir, FILE, most)?.context(BUSY)?))
}

/// What a person is told where a run holds it too long.
pub const BUSY: &str = "the watch is running a check now: try again in a minute";

/// None where another run holds it.
pub fn take(config_dir: &Path) -> Result<Option<Held>> {
    Ok(store::lock(config_dir, FILE, Duration::ZERO)?.map(Held))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_run_does_not_get_the_lock_until_the_first_lets_it_go() {
        let dir = tempfile::tempdir().unwrap();
        let first = take(dir.path()).unwrap();
        assert!(first.is_some());
        assert!(take(dir.path()).unwrap().is_none());
        drop(first);
        assert!(take(dir.path()).unwrap().is_some());
    }

    #[test]
    fn a_person_s_change_waits_for_a_run_and_says_so_where_it_takes_too_long() {
        let dir = tempfile::tempdir().unwrap();
        let run = take(dir.path()).unwrap();
        let short = Duration::from_millis(50);
        let error = wait(dir.path(), short).err().unwrap().to_string();
        assert_eq!(error, BUSY);
        drop(run);
        let held = wait(dir.path(), short).unwrap();
        assert!(take(dir.path()).unwrap().is_none(), "no run goes meanwhile");
        drop(held);
    }
}
