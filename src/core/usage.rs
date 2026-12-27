//! Aggregate counters only. No message strings; Claude's windows are asked
//! of the profile's own Claude Code (`limits::ClaudeCode`), and Antigravity's
//! of `agy` itself (`antigravity_quota`).
use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::antigravity_quota;
use super::limits::{self, ASKED_AGAIN, ClaudeCode, Limits};
use super::own_program::OwnProgram;
use super::recall::antigravity_scope;
use super::recall::codex_scope::{open_in, rollouts};
use super::usage_memo::Stamp;
use super::utc;
use serde::{Deserialize, Serialize};

/// A profile whose usage is read, and what a reader may need for it.
#[derive(Debug, Clone)]
pub struct Subject {
    pub profile: PathBuf,
    /// The person's home folder.
    pub home: PathBuf,
    pub cache_dir: PathBuf,
    /// What its agent is asked with.
    pub program: OwnProgram,
}

pub type Reader = fn(&Subject, SystemTime) -> Usage;
/// What was told last, at once, for an agent that takes seconds to answer.
pub type Recaller = fn(&Subject, SystemTime) -> Option<Usage>;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Usage {
    /// Claude's windows counted from its transcripts.
    Estimated {
        windows: Limits,
    },
    /// Claude's windows as its account's server counts them.
    Server {
        windows: Limits,
    },
    /// The windows as the agent itself told them, and when.
    Reported {
        observed: String,
        windows: Vec<Reported>,
    },
    Activity {
        recent_files: usize,
    },
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reported {
    /// The models it holds for, where the agent has limits of several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub name: Cow<'static, str>,
    pub percent: f64,
    pub minutes: Option<u64>,
    pub resets: Option<u64>,
}

impl Reported {
    /// Whether it has reset by `now`, in seconds of the Unix time.
    pub fn has_reset_at(&self, now: i64) -> bool {
        self.resets
            .is_some_and(|resets| i64::try_from(resets).is_ok_and(|t| t <= now))
    }

    /// How much of it is used, as exactly as the agent told. What it tells is
    /// not envai's to trust: there is no place past full.
    pub fn used(&self) -> f64 {
        self.percent.clamp(0.0, 100.0)
    }

    /// The same in whole percent, for a gauge.
    pub fn share(&self) -> u8 {
        self.used().round() as u8
    }

    /// Nothing of it was used, so there is nothing to reset yet.
    pub fn is_untouched(&self) -> bool {
        self.percent == 0.0 && self.resets.is_none()
    }
}

impl Usage {
    /// Claude's two windows, told or estimated; none for any other source.
    pub fn claude_windows(&self) -> Option<Limits> {
        match self {
            Usage::Estimated { windows } | Usage::Server { windows } => Some(*windows),
            _ => None,
        }
    }

    /// A window it tells of has reset by `now` (seconds of the Unix time),
    /// so it is to be read again whatever its age.
    pub fn outdated_at(&self, now: i64) -> bool {
        match self {
            Usage::Estimated { windows } | Usage::Server { windows } => windows.outdated_at(now),
            Usage::Reported { windows, .. } => {
                windows.iter().any(|window| window.has_reset_at(now))
            }
            Usage::Activity { .. } | Usage::Unavailable => false,
        }
    }
}

/// Claude's windows now, asked again where what it told is `again` old.
pub fn claude_windows(subject: &Subject, now: SystemTime, again: Duration) -> Option<Limits> {
    let claude = ClaudeCode::new(&subject.home, &subject.program);
    limits::of(&claude, &subject.profile, &subject.cache_dir, now, again)
}

pub fn claude(subject: &Subject, now: SystemTime) -> Usage {
    match claude_windows(subject, now, ASKED_AGAIN) {
        Some(windows) if windows.is_reported() => Usage::Server { windows },
        Some(windows) => Usage::Estimated { windows },
        None => Usage::Unavailable,
    }
}

pub fn claude_told(subject: &Subject, now: SystemTime) -> Option<Usage> {
    let windows = limits::told(&subject.profile, &subject.cache_dir, now)?;
    Some(Usage::Server { windows })
}

fn real_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_dir())
}

fn activity(files: &[PathBuf], now: SystemTime) -> Usage {
    let recent_files = files
        .iter()
        .filter_map(|p| p.symlink_metadata().ok()?.modified().ok())
        .filter(|time| {
            now.duration_since(*time)
                .is_ok_and(|d| d.as_secs() < 7 * 86400)
        })
        .count();
    Usage::Activity { recent_files }
}

pub fn antigravity(subject: &Subject, now: SystemTime) -> Usage {
    let home = &subject.profile;
    if let Some(told) = antigravity_quota::of(home, &subject.cache_dir, now) {
        return told;
    }
    if !real_dir(&home.join("brain")) {
        return Usage::Unavailable;
    }
    activity(&antigravity_scope::transcript_files(home), now)
}

/// The newest rollout of a Codex home as the disk tells it: what changes
/// whenever a rollout is written, resumed ones included.
pub fn codex_stamp(home: &Path) -> Option<Stamp> {
    Stamp::of(rollouts(home)?.first()?)
}

pub fn codex(subject: &Subject, now: SystemTime) -> Usage {
    let home = &subject.profile;
    let Some(files) = rollouts(home) else {
        return Usage::Unavailable;
    };
    files
        .iter()
        .take(16)
        .filter_map(|path| latest(home, path, now))
        .max_by_key(|(time, _)| *time)
        .map_or_else(|| activity(&files, now), |(_, usage)| usage)
}

// A resumed conversation can be newer than the date in its name. Bound I/O
// to the last 512 KiB of each candidate and ignore a partial opening line.
fn latest(home: &Path, path: &Path, now: SystemTime) -> Option<(SystemTime, Usage)> {
    const TAIL: u64 = 512 * 1024;
    let mut file = open_in(home, path)?;
    let start = file.metadata().ok()?.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).ok()?;
    bytes
        .split(|b| *b == b'\n')
        .skip(usize::from(start != 0))
        .filter_map(|line| report(line, now))
        .max_by_key(|(at, _)| *at)
}

// Deserialize only counter fields, skipping conversation and tool payloads.
#[derive(Deserialize)]
struct Event {
    timestamp: String,
    #[serde(rename = "type")]
    kind: String,
    payload: Payload,
}
#[derive(Deserialize)]
struct Payload {
    #[serde(rename = "type")]
    kind: String,
    rate_limits: Rates,
}
#[derive(Deserialize)]
struct Rates {
    limit_id: Option<String>,
    primary: Option<Snapshot>,
    secondary: Option<Snapshot>,
}
#[derive(Deserialize)]
struct Snapshot {
    used_percent: f64,
    resets_at: Option<u64>,
    window_minutes: Option<u64>,
}

fn report(line: &[u8], now: SystemTime) -> Option<(SystemTime, Usage)> {
    let event: Event = serde_json::from_slice(line).ok()?;
    if event.kind != "event_msg" || event.payload.kind != "token_count" {
        return None;
    }
    let at = utc::parse(&event.timestamp)?;
    if now.duration_since(at).ok()?.as_secs() >= 7 * 86400 {
        return None;
    }
    let rates = event.payload.rate_limits;
    if rates.limit_id.as_deref().is_some_and(|id| id != "codex") {
        return None;
    }
    let seconds = now.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    let windows: Vec<_> = [("primary", rates.primary), ("secondary", rates.secondary)]
        .into_iter()
        .filter_map(|(name, window)| {
            let w = window?;
            let percent = w.used_percent;
            let resets = w.resets_at;
            if !(0.0..=100.0).contains(&percent) || resets.is_some_and(|t| t <= seconds) {
                return None;
            }
            Some(Reported {
                group: None,
                name: name.into(),
                percent,
                resets,
                minutes: w.window_minutes,
            })
        })
        .collect();
    (!windows.is_empty()).then(|| {
        (
            at,
            Usage::Reported {
                observed: utc::written(at),
                windows,
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_is_outdated_once_a_window_it_tells_of_resets() {
        let now = 1_000;
        let codex = |resets: Option<u64>| Usage::Reported {
            observed: String::new(),
            windows: vec![
                Reported {
                    group: None,
                    name: "primary".into(),
                    percent: 10.0,
                    minutes: None,
                    resets: Some(5_000),
                },
                Reported {
                    group: None,
                    name: "secondary".into(),
                    percent: 10.0,
                    minutes: None,
                    resets,
                },
            ],
        };
        assert!(!codex(None).outdated_at(now), "no reset named");
        assert!(!codex(Some(1_001)).outdated_at(now), "ahead");
        assert!(codex(Some(1_000)).outdated_at(now), "at the second itself");
        assert!(codex(Some(999)).outdated_at(now), "past, in either window");
        assert!(!codex(Some(u64::MAX)).outdated_at(now), "beyond any clock");
        let mut windows = Limits::default();
        assert!(!Usage::Server { windows }.outdated_at(now));
        windows.week.resets = Some(now);
        assert!(Usage::Server { windows }.outdated_at(now));
        assert!(Usage::Estimated { windows }.outdated_at(now));
        assert!(!Usage::Activity { recent_files: 1 }.outdated_at(now));
        assert!(!Usage::Unavailable.outdated_at(now));
    }

    #[test]
    fn claudes_windows_are_given_whether_told_or_estimated_and_nothing_else_has_them() {
        let windows = Limits::default();
        assert_eq!(Usage::Server { windows }.claude_windows(), Some(windows));
        assert_eq!(Usage::Estimated { windows }.claude_windows(), Some(windows));
        assert_eq!(Usage::Unavailable.claude_windows(), None);
        assert_eq!(Usage::Activity { recent_files: 3 }.claude_windows(), None);
        let codex = Usage::Reported {
            observed: String::new(),
            windows: Vec::new(),
        };
        assert_eq!(codex.claude_windows(), None);
    }

    #[test]
    fn a_told_share_is_whole_and_never_past_empty_or_full() {
        for (percent, shown) in [
            (0.0, 0),
            (62.4, 62),
            (62.5, 63),
            (100.0, 100),
            (100.6, 100),
            (150.0, 100),
            (1e9, 100),
            (f64::INFINITY, 100),
            (-5.0, 0),
            (f64::NAN, 0),
        ] {
            let window = Reported {
                group: None,
                name: "week".into(),
                percent,
                minutes: Some(10_080),
                resets: None,
            };
            assert_eq!(window.share(), shown, "{percent}");
        }
    }
}
