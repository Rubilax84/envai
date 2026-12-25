//! What `only_readme` is asked with, from what scans found and know: by the
//! watch over every profile, and by a start over the one it starts.

use std::path::{Path, PathBuf};

use super::only_readme::{self, Against, OnlyReadme, Plugin, Rules};
use crate::core::scan::marketplace;
use crate::core::scan::opinion::JUDGE_SUSPICIOUS;
use crate::core::scan::{Finding, Severity, Ties};

/// Adds to `rules` those of `findings` that speak against the unit they are
/// in: a danger, or what a judge thinks odd.
pub fn note<'a>(rules: &mut Rules, findings: impl IntoIterator<Item = &'a Finding>) {
    let against = |found: &&Finding| {
        found.rule.severity == Severity::Danger || found.rule.id == JUDGE_SUSPICIOUS.id
    };
    for found in findings.into_iter().filter(against) {
        let of_file = rules.entry(found.file.clone()).or_default();
        of_file.insert(found.rule.id);
    }
}

/// Whether the README of the plugin at the real path `root` is all that
/// speaks against it, and nothing sends an agent there, by what was `found`
/// in the `profiles` and the `ties` of their files; or why not.
pub fn stays(
    root: &Path,
    found: &Rules,
    ties: &Ties,
    profiles: &[PathBuf],
) -> Result<OnlyReadme, Against> {
    let Some(doubts) = ties.readmes.of(root) else {
        return Err(Against::NotLookedAt);
    };
    only_readme::stays(&Plugin {
        root,
        found,
        doubts: Some(doubts),
        outside: &ties.outside(root),
        listed_plainly: marketplace::gives_nothing(profiles, root),
    })
}

#[cfg(test)]
mod tests;
