//! Aggregate counters only. No credentials, message strings or provider requests.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::limits::{self, Limits};
use super::recall::{antigravity_scope, codex_scope};
use super::utc;
use serde::Serialize;
use serde_json::Value;

pub type Reader = fn(&Path, &Path, SystemTime) -> Usage;

#[derive(Debug, Serialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Usage {
    Estimated {
        windows: Limits,
    },
    Reported {
        observed: String,
        windows: Vec<Reported>,
    },
    Activity {
        recent_files: usize,
    },
    Unavailable,
}

#[derive(Debug, Serialize)]
pub struct Reported {
    pub name: &'static str,
    pub percent: f64,
    pub minutes: Option<u64>,
    pub resets: Option<u64>,
}

pub fn claude(home: &Path, cache: &Path, now: SystemTime) -> Usage {
    limits::of(home, cache, now).map_or(Usage::Unavailable, |windows| Usage::Estimated { windows })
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

pub fn antigravity(home: &Path, _: &Path, now: SystemTime) -> Usage {
    if !real_dir(&home.join("brain")) {
        return Usage::Unavailable;
    }
    activity(&antigravity_scope::transcript_files(home), now)
}

pub fn codex(home: &Path, _: &Path, now: SystemTime) -> Usage {
    if !real_dir(&home.join("sessions")) {
        return Usage::Unavailable;
    }
    let mut files = codex_scope::rollout_files(home);
    files.retain(|file| {
        file.file_name()
            .is_some_and(|s| s.as_encoded_bytes().starts_with(b"rollout-"))
    });
    files.sort_by_cached_key(|p| {
        std::cmp::Reverse(p.symlink_metadata().and_then(|m| m.modified()).ok())
    });
    files
        .iter()
        .take(16)
        .filter_map(|path| latest(path, now))
        .max_by_key(|(time, _)| *time)
        .map_or_else(|| activity(&files, now), |(_, usage)| usage)
}

// A resumed conversation can be newer than the date in its name. Bound I/O
// to the last 512 KiB of each candidate and ignore a partial opening line.
fn latest(path: &Path, now: SystemTime) -> Option<(SystemTime, Usage)> {
    const TAIL: u64 = 512 * 1024;
    let mut file = File::open(path).ok()?;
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

fn report(line: &[u8], now: SystemTime) -> Option<(SystemTime, Usage)> {
    let event: Value = serde_json::from_slice(line).ok()?;
    let payload = &event["payload"];
    if event["type"] != "event_msg" || payload["type"] != "token_count" {
        return None;
    }
    let at = utc::parse(event["timestamp"].as_str()?)?;
    if now.duration_since(at).ok()?.as_secs() >= 7 * 86400 {
        return None;
    }
    let rates = &payload["rate_limits"];
    if rates["limit_id"].as_str().is_some_and(|id| id != "codex") {
        return None;
    }
    let seconds = now.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    let windows: Vec<_> = ["primary", "secondary"]
        .into_iter()
        .filter_map(|name| {
            let w = &rates[name];
            let percent = w["used_percent"].as_f64()?;
            let resets = w["resets_at"].as_u64();
            if !(0.0..=100.0).contains(&percent) || resets.is_some_and(|t| t <= seconds) {
                return None;
            }
            Some(Reported {
                name,
                percent,
                resets,
                minutes: w["window_minutes"].as_u64(),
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
