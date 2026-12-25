//! When a session's own transcript last recorded a compaction. A subagent's
//! compaction fires the same hooks with the main session's id and transcript
//! path, and nothing in the event tells the two apart; only the main
//! transcript's `compact_boundary` line is the main session's own.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::SystemTime;

use serde_json::Value;

use crate::core::plain_file;
use crate::core::utc;

/// How much of the transcript's end is read. A compaction the hooks are
/// about was written moments ago, and a transcript runs to hundreds of
/// megabytes: the whole of it is never read for this.
const TAIL_BYTES: u64 = 16 * 1024 * 1024;
const MARK: &[u8] = b"\"compact_boundary\"";

/// The moment of the last `compact_boundary` line in the end of `path`:
/// `Err` when the file cannot be read, `Ok(None)` when it holds none.
pub fn last(path: &Path) -> std::io::Result<Option<SystemTime>> {
    let mut file = plain_file::regular(path)?;
    let length = file.metadata()?.len();
    let start = length.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    Ok(tail
        .split(|byte| *byte == b'\n')
        .rev()
        .filter(|line| line.windows(MARK.len()).any(|part| part == MARK))
        .find_map(boundary_time))
}

/// Whether the session compacted at or after `since`; `None` when its
/// transcript cannot be read, which tells nothing either way.
pub fn since(path: &Path, since: SystemTime) -> Option<bool> {
    last(path).ok().map(|at| at.is_some_and(|at| at >= since))
}

fn boundary_time(line: &[u8]) -> Option<SystemTime> {
    let value: Value = serde_json::from_slice(line).ok()?;
    if value["type"] != "system" || value["subtype"] != "compact_boundary" {
        return None;
    }
    utc::parse(value["timestamp"].as_str()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn transcript(lines: &[&str]) -> tempfile::NamedTempFile {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), lines.join("\n")).unwrap();
        file
    }

    const OLD: &str =
        r#"{"type":"system","subtype":"compact_boundary","timestamp":"2026-12-01T10:00:00Z"}"#;
    const NEW: &str =
        r#"{"type":"system","subtype":"compact_boundary","timestamp":"2026-12-03T10:00:00Z"}"#;

    #[test]
    fn the_last_boundary_counts_and_a_quoted_one_does_not() {
        let quoted = r#"{"type":"user","timestamp":"2026-12-05T10:00:00Z","message":{"content":"the \"compact_boundary\" line"}}"#;
        let file = transcript(&[OLD, NEW, quoted]);
        let at = last(file.path()).unwrap().unwrap();
        assert_eq!(at, utc::parse("2026-12-03T10:00:00Z").unwrap());
        assert_eq!(since(file.path(), at), Some(true));
        assert_eq!(since(file.path(), at + Duration::from_secs(1)), Some(false));
    }

    #[test]
    fn no_boundary_or_no_file_is_no_compaction() {
        let file = transcript(&[r#"{"type":"user","timestamp":"2026-12-05T10:00:00Z"}"#]);
        assert_eq!(last(file.path()).unwrap(), None);
        assert!(last(Path::new("/nonexistent/x.jsonl")).is_err());
        assert_eq!(
            since(Path::new("/nonexistent/x.jsonl"), SystemTime::now()),
            None
        );
    }
}
