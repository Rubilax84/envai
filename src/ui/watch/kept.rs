//! What is said of one thing in the quarantine, by `envai watch` and by the
//! dashboard: what was found where, whether it came back, and how it is put
//! back. All of it but envai's own words is made safe and short here.

use std::collections::BTreeSet;
use std::path::Path;

use crate::core::fsutil::tilde;
use crate::core::scan::{escaped, shown as safe};
use crate::core::watch::quarantine::{Manifest, Noted};

use super::names::{self, end_of};
use super::reasons::{meaning, plain};
use super::shown;

/// The most characters of a file's path beside its line.
const PLACE: usize = 100;
/// The most findings listed of one thing, among others; asked about alone it
/// is listed whole.
const LISTED: usize = 5;

/// The file `noted` names, by its path inside what was moved; one outside it
/// by its whole path. As it is: not safe to show yet.
fn file(manifest: &Manifest, noted: &Noted, home: &Path) -> String {
    let inside = manifest.inside(noted);
    inside.map_or_else(
        || tilde(&noted.file, home),
        |inside| inside.to_string_lossy().into_owned(),
    )
}

fn at_line(file: String, noted: &Noted) -> String {
    match noted.line {
        0 => file,
        line => format!("{file}:{line}"),
    }
}

/// Where `noted` was found, among the words of a notice.
pub(super) fn place(manifest: &Manifest, noted: &Noted, most: usize, home: &Path) -> String {
    let file = names::safe(&file(manifest, noted, home));
    at_line(end_of(&file, most), noted)
}

/// The same with the room a line of a list has.
pub fn listed_place(manifest: &Manifest, noted: &Noted, home: &Path) -> String {
    let file = escaped(&file(manifest, noted, home));
    at_line(end_of(&file, PLACE), noted)
}

/// What the rule says, and the rule by its id.
pub fn why(noted: &Noted) -> String {
    let said = plain(&noted.rule);
    let id = escaped(&noted.rule);
    match said == id {
        true => id,
        false => format!("{said} ({id})"),
    }
}

/// Said of what was moved from the same place with the same files before.
pub fn again(manifest: &Manifest) -> Option<String> {
    (manifest.repeats > 0).then(|| {
        format!(
            "the same as before, moved {} times now: something installs it again, and it is moved \
             each time until you put it back, which trusts it",
            manifest.repeats + 1
        )
    })
}

/// The exact command that puts back what is in the quarantine by `id`.
pub fn restore_with(id: &str) -> String {
    format!("envai watch restore {}", escaped(id))
}

fn found(manifest: &Manifest, noted: &Noted, home: &Path) -> String {
    let place = listed_place(manifest, noted, home);
    format!("    {place}  {}", why(noted))
}

/// One thing in the list of `envai watch`.
pub(super) fn item(id: &str, manifest: &Manifest, home: &Path) -> Vec<String> {
    let from = provenance(manifest, home);
    let from = from.map_or(String::new(), |from| format!("  ({from})"));
    let mut lines = vec![format!(
        "  {}  {}{from}",
        escaped(id),
        shown(&manifest.original, home)
    )];
    let findings = manifest.findings.iter();
    lines.extend(findings.take(LISTED).map(|it| found(manifest, it, home)));
    match manifest.findings.len().saturating_sub(LISTED) {
        0 => {}
        more => lines.push(format!("    and {more} more")),
    }
    lines.extend(again(manifest).map(|again| format!("    {again}")));
    lines.push(format!(
        "    put it back and trust it: {}",
        restore_with(id)
    ));
    lines
}

/// What was found in what was moved, shown before a person decides on it.
pub fn manifest(manifest: &Manifest, home: &Path) -> String {
    let mut lines = vec![format!(
        "{} was moved at {} for:",
        shown(&manifest.original, home),
        escaped(&manifest.moved_at())
    )];
    let mut explained = BTreeSet::new();
    for noted in &manifest.findings {
        lines.push(found(manifest, noted, home));
        lines.push(format!("      {}", safe(&noted.excerpt)));
        // Once is enough for all that one rule found.
        if explained.insert(&noted.rule) {
            lines.extend(meaning(&noted.rule).map(|it| format!("      {it}")));
        }
    }
    lines.extend(again(manifest).map(|again| format!("It is {again}")));
    lines.extend(provenance(manifest, home).map(|from| format!("It was {from}")));
    lines.join("\n")
}

/// The rules that moved it, each once, in the order found.
pub fn rules(manifest: &Manifest) -> String {
    let mut rules: Vec<&str> = Vec::new();
    for noted in &manifest.findings {
        if !rules.contains(&noted.rule.as_str()) {
            rules.push(&noted.rule);
        }
    }
    rules.join(", ")
}

/// The profile it was read in and the envai that moved it, as far as its
/// note tells: none of an older envai's note.
pub fn provenance(manifest: &Manifest, home: &Path) -> Option<String> {
    let profile = manifest.profile.as_deref().map(|it| shown(it, home));
    let envai = manifest.envai.as_deref().map(escaped);
    match (profile, envai) {
        (Some(profile), Some(envai)) => Some(format!("read in {profile} by envai {envai}")),
        (Some(profile), None) => Some(format!("read in {profile}")),
        (None, Some(envai)) => Some(format!("moved by envai {envai}")),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests;
