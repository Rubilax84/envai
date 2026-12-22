//! `SubagentStart` for `envai recall --event`: a subagent starts with the
//! entries of this folder's past sessions closest to its task, each under the
//! address `envai recall --show` takes. The task is the parent's Agent call
//! (`subagent_task`); the parent's own transcript and entries younger than
//! [`MIN_AGE`] are left out, since the parent knows them, and a task close to
//! nothing gets nothing. The search runs within [`BUDGET`], far under the
//! hook's timeout: one that takes longer gives nothing, never a late start.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use super::cache::Cache;
use super::entry::minute;
use super::load::Unread;
use super::nearest::{Near, nearest};
use super::render;
use super::scope::TranscriptRef;
use super::search::SearchOutcome;
use super::subagent_task::task_of;
use crate::core::utc;

/// The transcripts the caller in a profile may read, as a recall there would.
pub type ScopeOf<'a> = &'a dyn Fn(&Path) -> Vec<TranscriptRef>;

/// The whole search, cached or not; the hook's own timeout is 10 s.
pub const BUDGET: Duration = Duration::from_millis(2500);
/// What the reading of older, uncached transcripts may take of it.
const OLDER_BUDGET: Duration = Duration::from_millis(1000);
/// How long the parent's transcript is given to show a call not written yet.
const LAG: Duration = Duration::from_millis(200);
pub const MIN_AGE: Duration = Duration::from_secs(5 * 60);
const LIMIT: usize = 5;
const RECENT: usize = 10;
/// The share of the task's weight an entry must hold (see `bm25::Ranked`).
/// Over a history of 1,500 sessions, tasks on its own work found entries at
/// 0.5 to 0.9, and tasks on unrelated work (another framework, baking) none
/// above 0.37.
pub const MIN_COVER: f32 = 0.45;
const TASK_CHARS: usize = 2000;
/// The task's terms it is searched by: the ones the fewest entries hold.
const TASK_TERMS: usize = 32;
const HEADING: &str = "Entries of past sessions in this folder closest to this task:";

/// What a just-started subagent is given, or `None` for nothing. `parent` is
/// the real path of the event's transcript, `profile` the one it lies in.
pub fn recalled(
    event: &Value,
    parent: &Path,
    profile: &Path,
    cache_dir: &Path,
    scope: ScopeOf<'_>,
) -> Option<String> {
    recalled_within(BUDGET, event, parent, profile, cache_dir, scope)
}

fn recalled_within(
    budget: Duration,
    event: &Value,
    parent: &Path,
    profile: &Path,
    cache_dir: &Path,
    scope: ScopeOf<'_>,
) -> Option<String> {
    let agent_type = event["agent_type"].as_str()?;
    event["agent_id"].as_str()?;
    let task = task_of(parent, agent_type, LAG)?;
    let query: String = task.chars().take(TASK_CHARS).collect();
    let transcripts = without(scope(profile), parent);
    let cache = Cache::new(cache_dir.to_path_buf());
    let near = near(SystemTime::now());
    let hits = within(budget, move || nearest(&transcripts, &cache, &query, &near))?;
    if hits.is_empty() {
        return None;
    }
    let lines = render::hits(&SearchOutcome {
        hits,
        unread: Unread::default(),
        by_words: None,
    });
    Some(format!("{HEADING}\n{lines}"))
}

fn near(now: SystemTime) -> Near {
    let before = now.checked_sub(MIN_AGE).unwrap_or(SystemTime::UNIX_EPOCH);
    Near {
        limit: LIMIT,
        terms: TASK_TERMS,
        min_cover: MIN_COVER,
        before: minute(&utc::written(before)),
        recent: RECENT,
        budget: OLDER_BUDGET,
    }
}

/// `transcripts` but the one at `parent` (a canonical path).
fn without(mut transcripts: Vec<TranscriptRef>, parent: &Path) -> Vec<TranscriptRef> {
    let name = parent.file_name();
    transcripts
        .retain(|t| t.path.file_name() != name || canonical(&t.path).as_deref() != Some(parent));
    transcripts
}

fn canonical(path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(path).ok()
}

/// `work`'s answer if it comes within `budget`, else `None`; the work left
/// running ends with the process.
pub fn within<T: Send + 'static>(
    budget: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver.recv_timeout(budget).ok()
}

#[cfg(test)]
mod tests;
