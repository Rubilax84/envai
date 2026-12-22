//! What the watch last told a person of. The system starts a run whenever a
//! file an agent reads changes, so a unit left in place would be told of on
//! every run; it is told of again only when what was found in it changed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::sweep::{Done, Survey};
use crate::core::scan;

const TOLD: &str = "watch-told.json";

/// Each unit left in place, with a hash of what was found in it and why.
pub type Told = BTreeMap<PathBuf, String>;

/// What `survey` and `done` leave in place.
pub fn of(survey: &Survey, done: &Done) -> Told {
    let held = survey.told.iter().map(|(unit, found)| {
        let why = survey.held.get(unit);
        (unit.clone(), hashed(&(found, why)))
    });
    let failed = done
        .failed
        .iter()
        .map(|(unit, why)| (unit.clone(), hashed(why)));
    held.chain(failed).collect()
}

fn hashed(what: &impl serde::Serialize) -> String {
    let bytes = serde_json::to_vec(what).unwrap_or_default();
    hex::encode(Sha256::digest(bytes))
}

/// Whether `unit` was not told of, as it is `now`, by the run before.
pub fn is_new(before: &Told, now: &Told, unit: &Path) -> bool {
    before.get(unit) != now.get(unit)
}

/// What the run before told of.
pub fn before(config_dir: &Path) -> Told {
    scan::store::load(config_dir, TOLD)
}

/// Kept for the next run, in place of what was.
pub fn keep(config_dir: &Path, now: &Told) -> anyhow::Result<()> {
    scan::store::save(config_dir, TOLD, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::watch::quarantine::Noted;

    fn found(rule: &str) -> Vec<Noted> {
        vec![Noted {
            file: "/h/.claude/skills/a/SKILL.md".into(),
            line: 1,
            rule: rule.into(),
            excerpt: "x".into(),
        }]
    }

    #[test]
    fn a_unit_is_new_until_told_of_and_again_when_what_is_in_it_changes() {
        let config = tempfile::tempdir().unwrap();
        let unit = PathBuf::from("/h/.claude/skills/a");
        let mut survey = Survey::default();
        survey.told.insert(unit.clone(), found("fetch-run"));
        let done = Done::default();
        let now = of(&survey, &done);
        let first = before(config.path());
        assert!(first.is_empty(), "nothing told yet");
        assert!(is_new(&first, &now, &unit));
        keep(config.path(), &now).unwrap();
        let kept = before(config.path());
        assert!(!is_new(&kept, &now, &unit), "the same, told of once");
        survey.told.insert(unit.clone(), found("exfiltration"));
        assert!(is_new(&kept, &of(&survey, &done), &unit), "found anew");
        survey.told.insert(unit.clone(), found("fetch-run"));
        survey.held.insert(unit.clone(), "a link above it".into());
        assert!(
            is_new(&kept, &of(&survey, &done), &unit),
            "left for another reason"
        );
    }

    #[test]
    fn a_unit_that_could_not_be_moved_is_told_of_once_for_each_reason() {
        let unit = PathBuf::from("/h/.claude/skills/b");
        let busy = Done {
            moved: Vec::new(),
            failed: vec![(unit.clone(), "busy".into())],
            ..Done::default()
        };
        let now = of(&Survey::default(), &busy);
        assert!(is_new(&Told::new(), &now, &unit));
        assert!(!is_new(&now, &now, &unit));
        let gone = Done {
            moved: Vec::new(),
            failed: vec![(unit.clone(), "no room".into())],
            ..Done::default()
        };
        assert!(is_new(&now, &of(&Survey::default(), &gone), &unit));
    }
}
