//! How a Claude profile's agents looked things up this week, as codeglance
//! counts it from the profile's own sessions. Counting reads every session
//! of the week, most of a second on a busy profile: it is asked away from
//! the screen, and given up on past a limit.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::core::fsutil::when_not_busy;
use crate::core::profile::Profile;

/// Longer than counting a busy profile takes; a codeglance that hangs is
/// not waited for.
pub const LIMIT: Duration = Duration::from_secs(10);
const DAYS: &str = "7";
/// How often a count still running is looked at.
const STEP: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct Week {
    /// Calls to codeglance's own tools: a map, an outline, a definition.
    #[serde(rename = "codeglance_calls")]
    pub lookups: u64,
    pub whole_file_reads: u64,
}

/// The profiles whose week is counted: Claude's, where its agent has
/// codeglance. codeglance counts only Claude's sessions.
pub fn counted<'a>(
    profiles: &'a [Profile],
    on: &'a BTreeSet<PathBuf>,
) -> impl Iterator<Item = &'a Profile> {
    let counted = |profile: &&Profile| profile.agent.is_claude() && on.contains(&profile.home);
    profiles.iter().filter(counted)
}

/// The week of the profile whose Claude keeps its sessions in `config_dir`,
/// if `program` counts it within `limit`. A codeglance too old to count a
/// profile's sessions fails, and so says nothing.
pub fn of(program: &Path, config_dir: &Path, limit: Duration) -> Option<Week> {
    let mut count = Command::new(program);
    count
        .args(["stats", "--config-dir"])
        .arg(config_dir)
        .args(["--days", DAYS, "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = when_not_busy(|| count.spawn()).ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if started.elapsed() < limit => thread::sleep(STEP),
            Ok(Some(_)) => return None,
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut said = String::new();
    child.stdout.take()?.read_to_string(&mut said).ok()?;
    serde_json::from_str(&said).ok()
}
