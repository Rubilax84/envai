//! Compaction summary handed from `PostCompact` to the first
//! `UserPromptSubmit` after it. Masked before writing and stored owner-only
//! in envai's recall cache folder. One no prompt took within `MAX_AGE` is
//! deleted, its session left; a new mask version deletes them all
//! (`stale`).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::mask::mask;
use crate::core::fsutil;

pub(super) const DIR_NAME: &str = "handoff";

/// How long a summary waits for the next prompt of its session.
const MAX_AGE: Duration = Duration::from_secs(3 * 24 * 60 * 60);

pub struct SummaryHandoff {
    dir: PathBuf,
    file: PathBuf,
}

impl SummaryHandoff {
    /// `None` when `cache_dir` is relative or `session` is empty.
    pub fn at(cache_dir: &Path, session: &str) -> Option<Self> {
        if !cache_dir.is_absolute() {
            return None;
        }
        let clean = sanitize(session);
        if clean.is_empty() {
            return None;
        }
        let dir = cache_dir.join(DIR_NAME);
        Some(Self {
            file: dir.join(format!("{clean}.txt")),
            dir,
        })
    }

    pub fn path(&self) -> &Path {
        &self.file
    }

    /// Masks and keeps `summary` for this session. Any previous summary (or
    /// planted symlink) is removed first; an empty summary leaves none.
    pub fn put(&self, summary: &str) {
        let _ = fs::remove_file(&self.file);
        forget_expired(&self.dir, SystemTime::now());
        let masked = mask(summary);
        if masked.trim().is_empty() || fsutil::private_dir(&self.dir).is_err() {
            return;
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, fsutil::PRIVATE_FILE);
        if let Ok(mut file) = options.open(&self.file) {
            let _ = file.write_all(masked.as_bytes());
        }
    }

    /// The waiting summary, left in place, or `None` if none is waiting (a
    /// blank one is removed). The caller [`Self::clear`]s it once used, so a
    /// failed use leaves it for the next prompt.
    pub fn waiting(&self) -> Option<String> {
        if expired(&self.file, SystemTime::now()) {
            self.clear();
            return None;
        }
        let summary = fs::read_to_string(&self.file).ok()?;
        if summary.trim().is_empty() {
            self.clear();
            return None;
        }
        Some(summary)
    }

    /// When the waiting summary was kept.
    pub fn kept_at(&self) -> Option<SystemTime> {
        fs::symlink_metadata(&self.file)
            .and_then(|found| found.modified())
            .ok()
    }

    pub fn clear(&self) {
        let _ = fs::remove_file(&self.file);
    }
}

/// Whether `path`, not followed if a link, was written longer than
/// `MAX_AGE` before `now`.
fn expired(path: &Path, now: SystemTime) -> bool {
    older_than(path, now, MAX_AGE)
}

/// Whether `path`, not followed if a link, was written longer than `age`
/// before `now`.
pub(super) fn older_than(path: &Path, now: SystemTime, age: Duration) -> bool {
    let written = fs::symlink_metadata(path).and_then(|found| found.modified());
    written.is_ok_and(|at| now.duration_since(at).is_ok_and(|was| was > age))
}

/// Deletes the summaries in `dir` that waited longer than `MAX_AGE`; a link
/// where the folder should be is not entered.
fn forget_expired(dir: &Path, now: SystemTime) {
    if !fs::symlink_metadata(dir).is_ok_and(|found| found.is_dir()) {
        return;
    }
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if expired(&entry.path(), now) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub(super) fn sanitize(session: &str) -> String {
    session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handoff() -> (tempfile::TempDir, SummaryHandoff) {
        let dir = tempfile::tempdir().unwrap();
        let handoff = SummaryHandoff::at(dir.path(), "1a2b3c4d").unwrap();
        (dir, handoff)
    }

    #[test]
    fn put_masks_secrets_and_waits_until_cleared() {
        let (_dir, handoff) = handoff();
        assert_eq!(handoff.waiting(), None);
        let secret = concat!("sk-ant-", "api03-1234567890abcdef1234567890");
        handoff.put(&format!("8. Current Work:\n token {secret}"));
        let raw = fs::read_to_string(handoff.path()).unwrap();
        assert!(!raw.contains(secret));
        assert!(raw.contains("[masked]"));
        let taken = handoff.waiting().unwrap();
        assert!(!taken.contains(secret));
        assert!(taken.contains("[masked]"));
        assert_eq!(handoff.waiting().as_deref(), Some(taken.as_str()));
        handoff.clear();
        assert_eq!(handoff.waiting(), None);
        assert!(!handoff.path().exists());
    }

    #[test]
    fn empty_summary_clears_previous_and_blank_file_returns_none() {
        let (_dir, handoff) = handoff();
        handoff.put("old");
        handoff.put(" \n");
        assert!(!handoff.path().exists());
        assert_eq!(handoff.waiting(), None);

        fs::create_dir_all(&handoff.dir).unwrap();
        fs::write(&handoff.file, "  \n").unwrap();
        assert_eq!(handoff.waiting(), None);
        assert!(!handoff.file.exists());
    }

    #[test]
    fn relative_cache_or_empty_session_is_none_and_traversal_stays_inside() {
        assert!(SummaryHandoff::at(Path::new(""), "s").is_none());
        assert!(SummaryHandoff::at(Path::new("relative/cache"), "s").is_none());
        let (dir, _) = handoff();
        assert!(SummaryHandoff::at(dir.path(), "").is_none());
        let escaped = SummaryHandoff::at(dir.path(), "../out").unwrap();
        escaped.put("summary");
        assert!(escaped.path().starts_with(dir.path().join(DIR_NAME)));
        assert!(!dir.path().parent().unwrap().join("out.txt").exists());
    }

    /// Written `days` ago.
    fn aged(path: &Path, days: u64) {
        let file = fs::File::options().write(true).open(path).unwrap();
        let ago = Duration::from_secs(days * 24 * 60 * 60);
        file.set_modified(SystemTime::now() - ago).unwrap();
    }

    #[test]
    fn a_summary_left_longer_than_its_time_is_not_handed_on_and_is_deleted() {
        let (dir, handoff) = handoff();
        handoff.put("summary");
        aged(handoff.path(), 2);
        assert_eq!(
            handoff.waiting().as_deref(),
            Some("summary"),
            "within its time"
        );
        aged(handoff.path(), 4);
        assert_eq!(handoff.waiting(), None);
        assert!(!handoff.path().exists());

        let left = SummaryHandoff::at(dir.path(), "left").unwrap();
        let recent = SummaryHandoff::at(dir.path(), "recent").unwrap();
        left.put("left behind");
        recent.put("recent");
        aged(left.path(), 4);
        aged(recent.path(), 1);
        handoff.put("next");
        assert!(!left.path().exists(), "another session's, too old");
        assert!(recent.path().exists() && handoff.path().exists());
    }

    #[cfg(unix)]
    #[test]
    fn an_old_link_in_place_of_the_folder_is_not_entered() {
        let (dir, handoff) = handoff();
        let elsewhere = dir.path().join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        let theirs = elsewhere.join("theirs.txt");
        fs::write(&theirs, "theirs").unwrap();
        aged(&theirs, 9);
        std::os::unix::fs::symlink(&elsewhere, &handoff.dir).unwrap();
        forget_expired(&handoff.dir, SystemTime::now());
        assert!(theirs.exists());
    }

    #[cfg(unix)]
    #[test]
    fn permissions_are_owner_only_and_symlink_is_not_followed() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, handoff) = handoff();
        handoff.put("summary");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(handoff.path()), 0o600);
        assert_eq!(mode(&handoff.dir), 0o700);

        let target = dir.path().join("target.txt");
        fs::write(&target, "mine").unwrap();
        fs::remove_file(handoff.path()).unwrap();
        std::os::unix::fs::symlink(&target, handoff.path()).unwrap();
        handoff.put("fresh");
        assert_eq!(fs::read_to_string(&target).unwrap(), "mine");
        assert!(!fs::symlink_metadata(handoff.path()).unwrap().is_symlink());
        assert_eq!(handoff.waiting().as_deref(), Some("fresh"));
    }
}
