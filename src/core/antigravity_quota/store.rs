//! The last answer about a profile's limits, in a file of envai's cache only
//! its owner may read: shares, resets and names of windows, and no login.
//! One that cannot be read, or another version wrote, is started afresh.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::core::fsutil;
use crate::core::usage::Reported;

const DIR: &str = "quota";
/// Raised when what is kept changes, so an older file is left.
const VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Answer {
    /// In seconds of the Unix time.
    pub(super) given: i64,
    pub(super) windows: Vec<Reported>,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    version: u32,
    /// When it was last asked, answered or not, in seconds of the Unix time.
    asked: i64,
    answer: Option<Answer>,
}

pub(super) struct Store {
    file: PathBuf,
    kept: Kept,
}

impl Store {
    pub(super) fn open(cache_dir: &Path, profile: &Path) -> Self {
        let digest = Sha256::digest(profile.as_os_str().as_encoded_bytes());
        let name = format!("{}.json", hex::encode(&digest[..8]));
        let file = cache_dir.join(DIR).join(name);
        let kept = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Kept>(&bytes).ok())
            .filter(|kept| kept.version == VERSION)
            .unwrap_or_default();
        Self { file, kept }
    }

    pub(super) fn answer(&self) -> Option<&Answer> {
        self.kept.answer.as_ref()
    }

    /// Whether to ask again: the last time is `fresh` ago or more (or ahead,
    /// by a clock set back), or a window has reset since.
    pub(super) fn is_due(&self, now: i64, fresh: Duration) -> bool {
        let age = now - self.kept.asked;
        let young = (0..i64::try_from(fresh.as_secs()).unwrap_or(i64::MAX)).contains(&age);
        let reset_since = self.answer().is_some_and(|answer| {
            answer
                .windows
                .iter()
                .any(|window| window.has_reset_at(now) && !window.has_reset_at(self.kept.asked))
        });
        !young || reset_since
    }

    /// Keeps that it was asked at `now`, and the answer where there was one;
    /// a cache that cannot be written only means asking again next time.
    pub(super) fn save(&mut self, answer: Option<Answer>, now: i64) {
        self.kept.version = VERSION;
        self.kept.asked = now;
        if answer.is_some() {
            self.kept.answer = answer;
        }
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

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const FRESH: Duration = Duration::from_secs(300);

    #[test]
    fn what_is_kept_is_its_owners_alone_and_of_this_version() {
        let cache = tempfile::tempdir().unwrap();
        let open = || Store::open(cache.path(), Path::new("/home/agy"));
        assert!(open().is_due(1_000, FRESH), "never asked");
        let answer = Answer {
            given: 1_000,
            windows: Vec::new(),
        };
        open().save(Some(answer), 1_000);
        assert!(!open().is_due(1_001, FRESH));
        assert_eq!(open().answer().unwrap().given, 1_000);
        assert!(open().is_due(999, FRESH), "a clock set back");

        let file = open().file;
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o077;
        assert_eq!((mode(&file), mode(file.parent().unwrap())), (0, 0));
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace("\"version\":1", "\"version\":2")).unwrap();
        assert!(open().answer().is_none(), "another version's");
        std::fs::write(&file, "{").unwrap();
        assert!(open().is_due(1_001, FRESH), "not readable");
    }
}
