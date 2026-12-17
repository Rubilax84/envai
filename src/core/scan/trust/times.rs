//! When each file was trusted, kept beside the trust store and apart from
//! it, so that the store reads as it always did, to an older envai too: a
//! file trusted before times were kept is listed with no date. Only a note
//! for the person: nothing is trusted or not by it.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;

use super::super::store;

const FILE: &str = "trusted-times.json";

/// Seconds since 1970, by the key a file is trusted under.
#[derive(Debug, Default)]
pub(super) struct Times(BTreeMap<String, u64>);

impl Times {
    pub(super) fn load(config_dir: &Path) -> Self {
        Self(store::load(config_dir, FILE))
    }

    pub(super) fn save(&self, config_dir: &Path) -> Result<()> {
        store::save(config_dir, FILE, &self.0)
    }

    /// When the file kept under `key` was trusted, where that is known.
    pub(super) fn at(&self, key: &str) -> Option<SystemTime> {
        let secs = self.0.get(key)?;
        Some(UNIX_EPOCH + Duration::from_secs(*secs))
    }

    /// `key` trusted at `secs`, or with no time; what it was before.
    pub(super) fn set(&mut self, key: &str, secs: Option<u64>) -> Option<u64> {
        match secs {
            Some(secs) => self.0.insert(key.to_owned(), secs),
            None => self.0.remove(key),
        }
    }
}

/// `time` in seconds since 1970; a clock before it, none.
pub(super) fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |it| it.as_secs())
}
