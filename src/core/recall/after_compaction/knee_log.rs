//! A local record of how each prompt after a compaction was judged, to find
//! later where the floor and the margin belong (the knee of how often an
//! entry is used by its cover): one tab-separated line per judged entry,
//! the time, its address, its cover, its share of the best match's cover,
//! whether it was shown and why not. A prompt that was skipped is one line
//! saying so. No word of a prompt or an entry is written: only numbers and
//! addresses. Owner-only in envai's recall cache, never followed through a
//! link, and kept under [`MAX_BYTES`] by turning the file over once.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::choose::{Judged, Verdict};
use crate::core::fsutil;
use crate::core::utc;

pub(crate) const FILE_NAME: &str = "after-compaction.log";
/// A line is about 60 bytes: some 4,000 judged entries, a few hundred prompts.
pub(super) const MAX_BYTES: u64 = 256 * 1024;
const OLDER: &str = "after-compaction.log.1";

pub(super) struct KneeLog {
    dir: PathBuf,
}

impl KneeLog {
    /// `None` when `cache_dir` is relative.
    pub(super) fn at(cache_dir: &Path) -> Option<Self> {
        cache_dir.is_absolute().then(|| Self {
            dir: cache_dir.to_path_buf(),
        })
    }

    pub(super) fn path(&self) -> PathBuf {
        self.dir.join(FILE_NAME)
    }

    /// One line per judged entry of `session`, `numbers[index]` its entry.
    pub(super) fn judged(&self, session: &str, judged: &[Judged], numbers: &[usize]) {
        let now = utc::written(SystemTime::now());
        let lines: String = judged
            .iter()
            .map(|j| {
                format!(
                    "{now}\t{session}#{}\t{:.3}\t{:.3}\t{}\t{}\n",
                    numbers[j.index],
                    j.cover,
                    j.ratio,
                    u8::from(j.verdict == Verdict::Picked),
                    j.verdict.word()
                )
            })
            .collect();
        self.append(&lines);
    }

    /// A prompt of `session` that was not searched, and why.
    pub(super) fn skipped(&self, session: &str, why: &str) {
        let now = utc::written(SystemTime::now());
        self.append(&format!("{now}\t{session}\t-\t-\t0\tskip:{why}\n"));
    }

    fn append(&self, lines: &str) {
        if lines.is_empty() || fsutil::private_dir(&self.dir).is_err() {
            return;
        }
        let path = self.path();
        match fs::symlink_metadata(&path) {
            Ok(found) if !found.is_file() => return,
            Ok(found) if found.len() + lines.len() as u64 > MAX_BYTES => {
                let _ = fs::rename(&path, self.dir.join(OLDER));
            }
            _ => {}
        }
        let mut options = OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, fsutil::PRIVATE_FILE);
        if let Ok(mut file) = options.open(&path) {
            let _ = file.write_all(lines.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judged(verdict: Verdict) -> Judged {
        Judged {
            index: 0,
            cover: 0.8,
            ratio: 1.0,
            verdict,
        }
    }

    #[cfg(unix)]
    #[test]
    fn lines_hold_numbers_and_addresses_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let cache = tempfile::tempdir().unwrap();
        let log = KneeLog::at(cache.path()).unwrap();
        log.judged(
            "aaaa1111",
            &[judged(Verdict::Picked), judged(Verdict::Margin)],
            &[12],
        );
        log.skipped("aaaa1111", "short");
        let text = fs::read_to_string(log.path()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(
            lines[0].ends_with("\taaaa1111#12\t0.800\t1.000\t1\tshown"),
            "{text}"
        );
        assert!(lines[1].ends_with("\t0\tmargin"), "{text}");
        assert!(
            lines[2].ends_with("\taaaa1111\t-\t-\t0\tskip:short"),
            "{text}"
        );
        let mode = fs::metadata(log.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn a_full_log_is_turned_over_once_and_stays_capped() {
        let cache = tempfile::tempdir().unwrap();
        let log = KneeLog::at(cache.path()).unwrap();
        let many: Vec<Judged> = (0..200).map(|_| judged(Verdict::Picked)).collect();
        for _ in 0..40 {
            log.judged("aaaa1111", &many, &[1]);
        }
        let size = |path: &Path| fs::metadata(path).map_or(0, |m| m.len());
        assert!(size(&log.path()) <= MAX_BYTES);
        assert!(size(&cache.path().join(OLDER)) <= MAX_BYTES);
        assert!(size(&cache.path().join(OLDER)) > 0, "turned over");
        assert!(KneeLog::at(Path::new("relative")).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_the_log_is_not_written_through() {
        let cache = tempfile::tempdir().unwrap();
        let target = cache.path().join("target");
        fs::write(&target, "mine").unwrap();
        let log = KneeLog::at(cache.path()).unwrap();
        std::os::unix::fs::symlink(&target, log.path()).unwrap();
        log.skipped("aaaa1111", "short");
        assert_eq!(fs::read_to_string(&target).unwrap(), "mine");
    }
}
