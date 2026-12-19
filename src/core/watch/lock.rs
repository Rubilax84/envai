//! One run at a time: a run takes the lock or leaves at once. The system
//! lets it go when the run ends, however it ends, so none is left stale.

use std::fs::File;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};

use crate::core::scan::store;

const FILE: &str = "watch.lock";

/// The lock, held while it lives.
pub struct Held(#[allow(dead_code)] File);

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
        // A child another test forks at this moment holds the lock's file
        // until it execs, so the lock comes back within a moment, not at once.
        let back = (0..100).any(|_| {
            let taken = take(dir.path()).unwrap().is_some();
            if !taken {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            taken
        });
        assert!(back);
    }
}
