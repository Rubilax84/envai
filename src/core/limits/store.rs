//! What was read of a profile's transcripts and the last answer, kept in a
//! file of envai's cache only its owner may read: the paths of the
//! transcripts, how far each was read, tokens by the minute and the limits
//! Claude recorded. Nothing a message said, and no login, is in it. One that
//! cannot be read, or another version wrote, is started afresh.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::scan::Scanned;
use super::windows::Limits;
use crate::core::fsutil;

const DIR: &str = "limits";
/// Raised when what is kept changes, so an older file is read afresh.
const VERSION: u32 = 1;

/// The file `profile`'s answer is kept in, named by a digest of its path.
pub fn kept_at(cache_dir: &Path, profile: &Path) -> PathBuf {
    let digest = Sha256::digest(profile.as_os_str().as_encoded_bytes());
    cache_dir
        .join(DIR)
        .join(format!("{}.json", hex::encode(&digest[..8])))
}

/// Forgets what was kept for `profile`, whose login changed: best effort,
/// as a file that is gone already is what was wanted.
pub fn forget(cache_dir: &Path, profile: &Path) {
    let _ = std::fs::remove_file(kept_at(cache_dir, profile));
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    version: u32,
    /// When `limits` was worked out, in seconds of the Unix time.
    at: i64,
    limits: Option<Limits>,
    files: BTreeMap<String, Scanned>,
}

pub(super) struct Store {
    file: PathBuf,
    kept: Kept,
}

impl Store {
    pub(super) fn open(cache_dir: &Path, profile: &Path) -> Self {
        let file = kept_at(cache_dir, profile);
        let kept = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Kept>(&bytes).ok())
            .filter(|kept| kept.version == VERSION)
            .unwrap_or_default();
        Self { file, kept }
    }

    /// The last answer, while it is younger than `fresh` (and not from a
    /// clock set ahead) and no window of it has reset since.
    pub(super) fn fresh(&self, now: i64, fresh: Duration) -> Option<Limits> {
        let age = now - self.kept.at;
        let young = (0..i64::try_from(fresh.as_secs()).unwrap_or(i64::MAX)).contains(&age);
        self.kept
            .limits
            .filter(|limits| young && !limits.outdated_at(now))
    }

    /// Forgets the transcripts no longer among `files`.
    pub(super) fn keep_only(&mut self, files: &[String]) {
        self.kept
            .files
            .retain(|path, _| files.binary_search(path).is_ok());
    }

    pub(super) fn scanned(&mut self, file: &str) -> &mut Scanned {
        self.kept.files.entry(file.to_owned()).or_default()
    }

    /// Keeps `limits` as worked out at `now`; a cache that cannot be
    /// written only means reading again next time.
    pub(super) fn save(&mut self, limits: Limits, now: i64) {
        self.kept.version = VERSION;
        self.kept.at = now;
        self.kept.limits = Some(limits);
        let Some(dir) = self.file.parent() else {
            return;
        };
        if fsutil::private_dir(dir).is_err() {
            return;
        }
        if let Ok(bytes) = serde_json::to_vec(&self.kept) {
            let _ = fsutil::write_atomic(&self.file, &bytes);
        }
    }
}
