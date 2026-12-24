//! What a start does with a plugin the watch leaves in place for its README:
//! it goes on, and the command shown there is a caution that names its line.
//! It asks what the watch asks, and more: a start that goes on is not looked
//! at again, a plugin left in place is.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::only_readme::Rules;
use super::readmes;
use crate::core::scan::{Finding, README_COMMAND, Report, Severity, readme};

/// `report`, of all that the agent of `profile` reads and with what a judge
/// found, the dangers that are only shown to a person in a README made
/// cautions.
pub fn eased(mut report: Report, profile: &Path) -> Report {
    let roots = report
        .dangers()
        .filter_map(|it| readme::plugin_of(&it.file));
    let mut roots: BTreeSet<PathBuf> = roots.map(Path::to_path_buf).collect();
    if roots.is_empty() {
        return report;
    }
    let mut found = Rules::new();
    readmes::note(&mut found, &report.findings);
    let profiles = [profile.to_path_buf()];
    roots.retain(|root| {
        !report.ties.readmes.is_kept_back(root)
            && !is_named(&report, root)
            && readmes::stays(root, &found, &report.ties, &profiles).is_ok()
    });
    let of_readme = |it: &&mut Finding| {
        let root = readme::plugin_of(&it.file);
        it.rule.severity == Severity::Danger && root.is_some_and(|root| roots.contains(root))
    };
    for found in report.findings.iter_mut().filter(of_readme) {
        found.excerpt = format!("{}: {}", found.rule.id, found.excerpt);
        found.rule = &README_COMMAND;
    }
    report
}

/// Whether settings or a file of servers outside the plugin at `root` name
/// anything in it.
fn is_named(report: &Report, root: &Path) -> bool {
    let named = report.references.range(root.to_path_buf()..);
    let mut inside = named.take_while(|(to, _)| to.starts_with(root));
    inside.any(|(_, by)| !by.starts_with(root))
}

#[cfg(test)]
mod tests;
