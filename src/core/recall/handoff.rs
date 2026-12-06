//! Compaction summary handed from `PostCompact` to the first
//! `UserPromptSubmit` after it. Masked before writing and stored owner-only
//! in envai's recall cache folder.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use super::mask::mask;
use crate::core::fsutil;

const DIR_NAME: &str = "handoff";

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

    /// Returns and removes the waiting summary, or `None` if none is waiting.
    pub fn take(&self) -> Option<String> {
        let summary = fs::read_to_string(&self.file).ok();
        let _ = fs::remove_file(&self.file);
        summary.filter(|s| !s.trim().is_empty())
    }
}

fn sanitize(session: &str) -> String {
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
    fn put_masks_secrets_and_take_consumes_once() {
        let (_dir, handoff) = handoff();
        assert_eq!(handoff.take(), None);
        let secret = "sk-ant-api03-1234567890abcdef1234567890";
        handoff.put(&format!("8. Current Work:\n token {secret}"));
        let raw = fs::read_to_string(handoff.path()).unwrap();
        assert!(!raw.contains(secret));
        assert!(raw.contains("[masked]"));
        let taken = handoff.take().unwrap();
        assert!(!taken.contains(secret));
        assert!(taken.contains("[masked]"));
        assert_eq!(handoff.take(), None);
        assert!(!handoff.path().exists());
    }

    #[test]
    fn empty_summary_clears_previous_and_blank_file_returns_none() {
        let (_dir, handoff) = handoff();
        handoff.put("old");
        handoff.put(" \n");
        assert!(!handoff.path().exists());
        assert_eq!(handoff.take(), None);

        fs::create_dir_all(&handoff.dir).unwrap();
        fs::write(&handoff.file, "  \n").unwrap();
        assert_eq!(handoff.take(), None);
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
        assert_eq!(handoff.take().as_deref(), Some("fresh"));
    }
}
