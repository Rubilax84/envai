//! `--since`: the moment a search starts from, said as a span back from now
//! (`30m`, `3h`, `2d`, `1w`) or as a day (`2026-12-08`, from its first
//! minute, universal time). An entry is kept when it was written in that
//! minute or later; a transcript last written before it holds none, so it
//! is not read at all.

use std::time::{Duration, SystemTime};

use anyhow::{Result, bail};

use super::scope::TranscriptRef;
use crate::core::utc;

const UNITS: &[(char, u64)] = &[
    ('m', 60),
    ('h', 60 * 60),
    ('d', 24 * 60 * 60),
    ('w', 7 * 24 * 60 * 60),
];
const EXPECTED: &str = "a span back from now (30m, 3h, 2d, 1w) or a day (2026-12-08)";

/// When a search starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Since {
    at: SystemTime,
    /// `at` as entries say their time, `YYYY-MM-DD HH:MM` (universal time).
    minute: String,
}

impl Since {
    /// `raw` read as of `now`.
    pub fn parse(raw: &str, now: SystemTime) -> Result<Self> {
        let raw = raw.trim();
        let Some(at) = day(raw).or_else(|| back(raw, now)) else {
            bail!("--since {raw:?} is not {EXPECTED}");
        };
        // Entries only record minutes. Pruning by a more precise file time
        // would drop matches near the beginning of the cutoff minute.
        let seconds = at
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds - seconds % 60);
        let written = utc::written(at);
        Ok(Self {
            at,
            minute: written[..16].replacen('T', " ", 1),
        })
    }

    /// The first minute it keeps, `YYYY-MM-DD HH:MM` (universal time).
    pub fn minute(&self) -> &str {
        &self.minute
    }

    /// Whether a transcript may hold an entry this late.
    pub fn may_hold(&self, transcript: &TranscriptRef) -> bool {
        transcript.modified >= self.at
    }

    /// Whether an entry written at `time` (`YYYY-MM-DD HH:MM`) is this late;
    /// one with no time is not.
    pub fn keeps(&self, time: &str) -> bool {
        time >= self.minute.as_str()
    }
}

fn day(raw: &str) -> Option<SystemTime> {
    let well_formed = raw.len() == 10
        && raw.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    well_formed.then(|| utc::parse(&format!("{raw}T00:00:00Z")))?
}

fn back(raw: &str, now: SystemTime) -> Option<SystemTime> {
    let unit = raw.chars().last()?;
    let &(_, seconds) = UNITS.iter().find(|(name, _)| *name == unit)?;
    let count = &raw[..raw.len() - 1];
    if count.is_empty() || !count.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let count: u64 = count.parse().ok().filter(|&count| count > 0)?;
    now.checked_sub(Duration::from_secs(count.checked_mul(seconds)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> SystemTime {
        utc::parse("2026-12-09T12:34:56Z").unwrap()
    }

    fn minute(raw: &str) -> Option<String> {
        Since::parse(raw, now()).ok().map(|since| since.minute)
    }

    #[test]
    fn a_span_counts_back_from_now_in_each_unit() {
        assert_eq!(minute("30m").as_deref(), Some("2026-12-09 12:04"));
        assert_eq!(minute("3h").as_deref(), Some("2026-12-09 09:34"));
        assert_eq!(minute("2d").as_deref(), Some("2026-12-07 12:34"));
        assert_eq!(minute(" 1w ").as_deref(), Some("2026-12-02 12:34"));
    }

    #[test]
    fn a_day_starts_at_its_first_minute() {
        assert_eq!(minute("2026-12-08").as_deref(), Some("2026-12-08 00:00"));
        assert_eq!(minute("2024-02-29").as_deref(), Some("2024-02-29 00:00"));
    }

    #[test]
    fn anything_else_is_refused_and_says_what_is_expected() {
        for raw in [
            "",
            "h",
            "3",
            "3x",
            "-3h",
            "+3h",
            "0h",
            "3.5h",
            "3hh",
            "2026-02-30",
            "2026-12-8",
            "2026/12/08",
            "26-12-08",
            "99999999999999999999d",
            "999999999999999999w",
        ] {
            assert_eq!(minute(raw), None, "{raw:?} was taken");
        }
        let error = Since::parse("soon", now()).unwrap_err().to_string();
        assert!(
            error.contains("30m, 3h, 2d, 1w") && error.contains("2026-12-08"),
            "{error}"
        );
    }

    #[test]
    fn an_entry_is_kept_from_the_minute_on_and_one_with_no_time_is_not() {
        let since = Since::parse("2026-12-08", now()).unwrap();
        assert!(since.keeps("2026-12-08 00:00"));
        assert!(since.keeps("2026-12-09 10:00"));
        assert!(!since.keeps("2026-12-07 23:59"));
        assert!(!since.keeps(""));
    }

    #[test]
    fn a_transcript_last_written_before_it_cannot_hold_a_later_entry() {
        let since = Since::parse("1h", now()).unwrap();
        let transcript = |modified| TranscriptRef {
            path: "/t.jsonl".into(),
            profile: "/p".into(),
            modified,
            address: super::super::scope::Address {
                session: "s".into(),
                agent: None,
            },
            format: super::super::format::Format::Claude,
        };
        let start = utc::parse("2026-12-09T11:34:00Z").unwrap();
        assert!(since.keeps("2026-12-09 11:34"));
        assert!(since.may_hold(&transcript(start)));
        assert!(!since.may_hold(&transcript(start - Duration::from_nanos(1))));
        assert!(since.may_hold(&transcript(now())));
    }
}
