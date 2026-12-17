//! A line for each run, in envai's own folder, readable by its owner
//! alone; kept short by dropping the oldest lines.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::SystemTime;

use anyhow::Result;

use crate::core::fsutil::{private_dir, write_atomic};
use crate::core::local_time;
use crate::core::scan::{escaped, store};

const FILE: &str = "watch.log";
/// The most it keeps; past it, the newer half stays.
pub const MOST: usize = 256 * 1024;

/// `line`, said at `now`, after the rest.
pub fn append(config_dir: &Path, now: SystemTime, line: &str) -> Result<()> {
    let path = store::file(config_dir, FILE);
    if let Some(dir) = path.parent() {
        private_dir(dir)?;
    }
    let line = format!("{} {}\n", local_time::shown(now), escaped(line));
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(line.as_bytes())?;
    if file.metadata()?.len() as usize > MOST {
        let text = fs::read(&path)?;
        let cut = text.len() - MOST / 2;
        let start = text[cut..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(text.len(), |at| cut + at + 1);
        write_atomic(&path, &text[start..])?;
    }
    Ok(())
}

/// Whether the watch ever ran here, as far as its log goes.
pub fn has_run(config_dir: &Path) -> bool {
    store::file(config_dir, FILE).exists()
}

/// The newest line.
pub fn last(config_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(store::file(config_dir, FILE)).ok()?;
    text.lines().next_back().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_line_for_each_run_the_oldest_dropped_past_the_most() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(last(dir.path()), None);
        assert!(!has_run(dir.path()));
        let now = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_797_504_798);
        append(dir.path(), now, "first\nline").unwrap();
        assert!(has_run(dir.path()));
        let said = last(dir.path()).unwrap();
        let (when, what) = said.split_at(26);
        assert_eq!(when, local_time::shown(now), "on the person's clock");
        assert_eq!(what, " first\\u{000A}line");
        let path = store::file(dir.path(), FILE);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let long = "x".repeat(1000);
        for _ in 0..300 {
            append(dir.path(), now, &long).unwrap();
        }
        append(dir.path(), now, "newest").unwrap();
        let size = fs::metadata(&path).unwrap().len() as usize;
        assert!((MOST / 2 - 1100..=MOST).contains(&size), "{size}");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("2026-12-1"), "whole lines are kept");
        assert!(!text.contains("first"));
        assert!(text.ends_with(" newest\n"));
    }
}
