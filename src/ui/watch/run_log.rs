//! The log's line for each run, shown as the last run by `envai watch` and
//! the dashboard, after the time it was written at.

use std::path::Path;
use std::time::Duration;

use crate::core::scan::escaped;
use crate::core::watch::notify::Shown;
use crate::core::watch::quarantine::Manifest;
use crate::core::watch::sweep::{Done, Survey};
use crate::ui::{ago, scan};

use super::kept::{again, listed_place, why};
use super::shown;

pub const BUSY: &str = "another run was going: this one left";

/// The line of a run that took `took`.
pub fn logged(survey: &Survey, done: &Done, home: &Path, took: Duration) -> String {
    let mut parts = vec![format!(
        "moved {}, told of {}, could not move {}, cautions {}, took {}",
        done.moved.len(),
        survey.told.len(),
        done.failed.len(),
        survey.cautions,
        ago::took(took)
    )];
    for (at, (id, manifest)) in done.moved.iter().enumerate() {
        parts.push(moved(id, manifest, at == 0, home));
    }
    for (unit, why) in &done.failed {
        parts.push(format!("not moved {}: {why}", shown(unit, home)));
    }
    for unit in &done.harmless {
        parts.push(format!(
            "{} changed meanwhile, no danger in it now",
            shown(unit, home)
        ));
    }
    for (unit, why) in &survey.held {
        parts.push(format!("left {}: {why}", shown(unit, home)));
    }
    parts.extend(scan::rules_only(survey.unjudged));
    parts.join("; ")
}

/// What a line of `logged` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run<'a> {
    pub moved: usize,
    pub told: usize,
    pub failed: usize,
    pub cautions: usize,
    /// What it names after its counts, where it names anything.
    pub named: Option<&'a str>,
}

/// The other way round from `logged`. None for the line of a run that failed
/// or left, and for one another envai wrote in other words.
pub fn read(line: &str) -> Option<Run<'_>> {
    let (counts, named) = match line.split_once("; ") {
        Some((counts, named)) => (counts, Some(named)),
        None => (line, None),
    };
    let mut parts = counts.split(", ");
    let mut count = |word: &str| parts.next()?.strip_prefix(word)?.parse().ok();
    let run = Run {
        moved: count("moved ")?,
        told: count("told of ")?,
        failed: count("could not move ")?,
        cautions: count("cautions ")?,
        named,
    };
    parts.next()?.strip_prefix("took ")?;
    parts.next().is_none().then_some(run)
}

/// What was moved, by its id; of the `first`, what the notice was about, also
/// where the danger is. The rest is what `envai watch` lists.
fn moved(id: &str, manifest: &Manifest, first: bool, home: &Path) -> String {
    let mut said = format!("{id} {}", shown(&manifest.original, home));
    if let Some(noted) = manifest.first().filter(|_| first) {
        let place = listed_place(manifest, noted, home);
        said.push_str(&format!(": {place} {}", why(noted)));
    }
    if let Some(again) = again(manifest) {
        said.push_str(&format!(", {again}"));
    }
    if first {
        said.push_str("; envai watch shows it and puts it back");
    }
    said
}

/// What the log says of how a run's notice went; nothing where
/// `terminal-notifier`, or the system's command where it is not there,
/// showed it.
pub fn how_shown(shown: &Shown) -> Option<String> {
    let refused = shown.refused.as_deref().map(escaped);
    match (shown.shown, refused) {
        (true, None) => None,
        (true, Some(why)) => Some(format!(
            "the notice went through Script Editor, as terminal-notifier failed: {why}"
        )),
        (false, None) => Some("no notice could be shown".into()),
        (false, Some(why)) => Some(format!(
            "no notice could be shown; terminal-notifier failed: {why}"
        )),
    }
}

/// The line of a run that ended before it moved anything.
pub fn failed(why: &anyhow::Error) -> String {
    format!("failed, nothing was moved: {why:#}")
}

/// What is said after a run's own words when it could not write down what
/// the next run and `envai watch` go by.
pub fn not_kept(why: &anyhow::Error) -> String {
    format!("could not keep what it found: {why:#}")
}

#[cfg(test)]
mod tests;
