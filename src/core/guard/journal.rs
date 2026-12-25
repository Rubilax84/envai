//! What the hook noticed, one line of JSON for each call, a file for each
//! day (universal time) in envai's own folder. Secrets are masked before a
//! line is written. Only calls something was noticed in, or that do something
//! outside this computer, are kept.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use super::event::Call;
use super::outward::Outward;
use super::weigh::{Weighed, Weight};
use crate::core::agent::AgentKind;
use crate::core::fsutil::{PRIVATE_FILE, private_dir};
use crate::core::utc;

const DIR: &str = "guard";
const ENDING: &str = ".jsonl";
/// How long a day is kept.
pub const DAYS_KEPT: u64 = 30;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Past this a day takes no more: a journal is no place to fill a disk from.
const DAY_BYTES: u64 = 4 * 1024 * 1024;
/// Past this a day takes no more of what only goes outside, so that there is
/// room for what is worth a question.
const OUTWARD_BYTES: u64 = 3 * 1024 * 1024;
/// The most parts kept of one call.
const PARTS: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Universal time, to the second.
    pub time: String,
    pub agent: AgentKind,
    pub session: String,
    pub folder: Option<PathBuf>,
    pub found: Vec<Found>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<String>,
    /// What it does outside this computer. An older envai passes over it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outward: Vec<Outward>,
    /// How long it took to look at the call.
    pub took_us: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub rule: String,
    /// Whether it would be worth a question before it runs.
    pub asks: bool,
    pub part: String,
}

impl Record {
    /// None where nothing was noticed, all of the call was read and it does
    /// nothing outside.
    pub fn of(call: &Call, weighed: &Weighed, now: SystemTime, took: Duration) -> Option<Self> {
        let is_quiet = weighed.noticed.is_empty() && weighed.unread.is_none();
        if is_quiet && weighed.outward.is_empty() {
            return None;
        }
        // What is worth a question first, so that it is not what is cut off.
        let mut noticed: Vec<_> = weighed.noticed.iter().collect();
        noticed.sort_by_key(|each| std::cmp::Reverse(each.weight));
        let found = noticed.into_iter().take(PARTS).map(|each| Found {
            rule: each.rule.id.to_owned(),
            asks: each.weight == Weight::Ask,
            part: each.masked(),
        });
        Some(Self {
            time: utc::written(now),
            agent: call.agent,
            session: call.session.clone(),
            folder: call.folder.clone(),
            found: found.collect(),
            unread: weighed.unread.map(str::to_owned),
            outward: weighed.outward.clone(),
            took_us: took.as_micros().try_into().unwrap_or(u64::MAX),
        })
    }

    pub fn asks(&self) -> bool {
        self.found.iter().any(|each| each.asks)
    }

    /// How large a day may be and still take it.
    fn room(&self) -> u64 {
        match self.found.is_empty() && self.unread.is_none() {
            true => OUTWARD_BYTES,
            false => DAY_BYTES,
        }
    }
}

/// What was kept on one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    /// `2026-12-08`.
    pub name: String,
    pub records: Vec<Record>,
    /// Whether it grew so large that not all that went outside is in it.
    pub cut: bool,
}

pub struct Journal {
    dir: PathBuf,
}

impl Journal {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            dir: config_dir.join(DIR),
        }
    }

    /// Adds `record` to the file of its day. The first of a day takes away
    /// the days that are too old. One write in append mode: agents work side
    /// by side, and a line is never mixed with another's.
    pub fn add(&self, record: &Record, now: SystemTime) -> anyhow::Result<()> {
        private_dir(&self.dir)?;
        let mut line = serde_json::to_vec(record)?;
        line.push(b'\n');
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(PRIVATE_FILE)
            .open(self.dir.join(format!("{}{ENDING}", day(now))))?;
        let size = file.metadata()?.len();
        if size == 0 {
            self.forget_old(now);
        }
        if size < record.room() {
            file.write_all(&line)?;
        }
        Ok(())
    }

    /// The days there are, oldest first; none where nothing was ever kept.
    pub fn days(&self) -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(&self.dir) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut days = Vec::new();
        for entry in entries {
            let name = entry?.file_name();
            let day = name.to_str().and_then(|name| name.strip_suffix(ENDING));
            days.extend(day.filter(|day| is_day(day)).map(str::to_owned));
        }
        days.sort();
        Ok(days)
    }

    /// What was kept on `day`; a line that cannot be read is passed over.
    pub fn of_day(&self, day: &str) -> io::Result<Day> {
        let bytes = fs::read(self.dir.join(format!("{day}{ENDING}")))?;
        let lines = bytes.split(|byte| *byte == b'\n');
        let records = lines.filter_map(|line| serde_json::from_slice(line).ok());
        Ok(Day {
            name: day.to_owned(),
            records: records.collect(),
            cut: bytes.len() as u64 >= OUTWARD_BYTES,
        })
    }

    /// One that cannot be taken away now is tried again tomorrow.
    fn forget_old(&self, now: SystemTime) {
        let Some(oldest) = now.checked_sub(DAY * DAYS_KEPT as u32).map(day) else {
            return;
        };
        let days = self.days().unwrap_or_default();
        for old in days.into_iter().filter(|day| *day < oldest) {
            let _ = fs::remove_file(self.dir.join(format!("{old}{ENDING}")));
        }
    }
}

/// `2026-12-08`.
fn day(time: SystemTime) -> String {
    utc::written(time)[..10].to_owned()
}

fn is_day(name: &str) -> bool {
    let well = |(at, byte): (usize, u8)| match at {
        4 | 7 => byte == b'-',
        _ => byte.is_ascii_digit(),
    };
    name.len() == 10 && name.bytes().enumerate().all(well)
}

#[cfg(test)]
mod tests;
