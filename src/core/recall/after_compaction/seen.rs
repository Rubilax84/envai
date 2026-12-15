//! What a session's compaction left to search, and what was put back since:
//! how many entries the transcript held when the compaction was confirmed
//! (each of them is from before it), when the pool was built, and the
//! numbers of the entries already put back, which are in the agent's
//! context and are not put back again until the next compaction. Its
//! presence is what says a session compacted: a prompt of a session that
//! never did reads one missing file and stops.

use serde::{Deserialize, Serialize};

use super::store::SessionDir;
use crate::core::recall::cache::Stamp;

const FILE: &str = "seen.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Seen {
    /// The entries from before the compaction: numbers 1 to `limit`.
    pub limit: usize,
    /// When the pool was built, in nanoseconds since 1970: its cache stamp.
    pub built: u128,
    /// Sorted, no repeats.
    pub shown: Vec<usize>,
}

impl Seen {
    pub(super) fn new(limit: usize, built: u128) -> Self {
        Self {
            limit,
            built,
            shown: Vec::new(),
        }
    }

    pub(super) fn load(dir: &SessionDir) -> Option<Self> {
        serde_json::from_str(&dir.read(FILE)?).ok()
    }

    pub(super) fn save(&self, dir: &SessionDir) -> bool {
        serde_json::to_vec(self).is_ok_and(|bytes| dir.write(FILE, &bytes))
    }

    /// The stamp the pool built with this state is cached under.
    pub(super) fn stamp(&self) -> Stamp {
        Stamp {
            length: self.limit as u64,
            written: self.built,
        }
    }

    pub(super) fn was_shown(&self, number: usize) -> bool {
        self.shown.binary_search(&number).is_ok()
    }

    pub(super) fn add(&mut self, numbers: impl IntoIterator<Item = usize>) {
        self.shown.extend(numbers);
        self.shown.sort_unstable();
        self.shown.dedup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_state_reads_back_and_shown_stays_sorted() {
        let cache = tempfile::tempdir().unwrap();
        let dir = SessionDir::at(cache.path(), "s").unwrap();
        assert_eq!(Seen::load(&dir), None, "no compaction, no state");
        assert!(dir.renew());
        let mut seen = Seen::new(40, 7);
        seen.add([9, 3, 9]);
        assert!(seen.was_shown(3) && seen.was_shown(9) && !seen.was_shown(4));
        assert!(seen.save(&dir));
        assert_eq!(Seen::load(&dir), Some(seen.clone()));
        assert_eq!(
            seen.stamp(),
            Stamp {
                length: 40,
                written: 7
            }
        );
    }
}
