//! How a Claude profile's agents looked things up this week, as codeglance
//! counts it from the profile's own sessions. Counting reads every session
//! of the week, most of a second on a busy profile: it is asked away from
//! the screen, and given up on past a limit.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

use crate::core::bounded;
use crate::core::profile::Profile;

/// Longer than counting a busy profile takes; a codeglance that hangs is
/// not waited for.
pub const LIMIT: Duration = Duration::from_secs(10);
const DAYS: &str = "7";
/// Far more than the counts it prints.
const ANSWER_BYTES: usize = 64 * 1024;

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
        .args(["--days", DAYS, "--json"]);
    let said = bounded::output(&mut count, limit, ANSWER_BYTES).ok()?;
    if !said.status.success() {
        return None;
    }
    serde_json::from_slice(&said.stdout).ok()
}
