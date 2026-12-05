//! Which version of a program is the newest out: asked of where it is
//! published at most once a day, beside the screen, and kept with the time
//! it was learnt.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};

use super::fsutil::{private_dir, when_not_busy, write_atomic};
use super::os::THIS_COMPUTER;
use super::release::Version;

/// Keeps envai from asking by itself whether there is a newer one, of
/// itself or of a program it offers.
pub const SILENCE_VAR: &str = "ENVAI_NO_UPDATE_CHECK";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Where a program is published, asked only which version is the newest.
pub trait Newest {
    fn newest(&self) -> Result<Version>;
}

/// Whether the person told envai not to ask.
pub fn is_silenced() -> bool {
    std::env::var_os(SILENCE_VAR).is_some()
}

/// The version `program` says it is, where it says it as `name <version>`.
pub fn version_said(program: &Path, name: &str) -> Result<Option<Version>> {
    let said = when_not_busy(|| Command::new(program).arg("--version").output());
    let said = said.with_context(|| format!("{THIS_COMPUTER} cannot run {}", program.display()))?;
    let said = String::from_utf8_lossy(&said.stdout);
    let version = said
        .trim()
        .strip_prefix(name)
        .and_then(|rest| rest.strip_prefix(' '));
    Ok(version.and_then(|version| version.parse().ok()))
}

/// What was found out about the newest version, kept so that nobody is asked
/// more than once a day.
pub struct Known {
    file: PathBuf,
}

impl Known {
    pub fn at(file: PathBuf) -> Self {
        Self { file }
    }

    /// The newest there is, as far as was learnt.
    pub fn newest(&self) -> Option<Version> {
        fs::read_to_string(&self.file).ok()?.trim().parse().ok()
    }

    /// The newest there is, if it is newer than `current`.
    pub fn newer_than(&self, current: &Version) -> Option<Version> {
        self.newest().filter(|newest| newest > current)
    }

    /// An answer of the future is as good as none: the clock was moved.
    pub fn is_stale(&self, now: SystemTime) -> bool {
        let told = fs::metadata(&self.file).and_then(|file| file.modified());
        let age = told.ok().and_then(|told| now.duration_since(told).ok());
        age.is_none_or(|age| age >= DAY)
    }

    /// No answer is kept too, as what was known: without a network each start
    /// would ask again.
    pub fn learn(&self, source: &dyn Newest) -> Result<Version> {
        let answer = source.newest();
        let kept = match &answer {
            Ok(version) => version.to_string(),
            Err(_) => fs::read_to_string(&self.file).unwrap_or_default(),
        };
        if let Some(dir) = self.file.parent() {
            private_dir(dir)?;
        }
        write_atomic(&self.file, kept.as_bytes())?;
        answer
    }

    /// Asks `source` beside the caller when what is known is a day old, and
    /// tells the newest it hears where it is `wanted`. Nothing is told when
    /// there was no need to ask or no answer: the receiver just ends.
    pub fn watch(
        self,
        source: impl Newest + Send + 'static,
        now: SystemTime,
        wanted: impl FnOnce(&Version) -> bool + Send + 'static,
    ) -> Receiver<Version> {
        let (tell, heard) = channel();
        if self.is_stale(now) {
            thread::spawn(move || {
                if let Ok(newest) = self.learn(&source)
                    && wanted(&newest)
                {
                    let _ = tell.send(newest);
                }
            });
        }
        heard
    }
}
