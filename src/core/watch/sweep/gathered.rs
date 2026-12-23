//! What was found in all the profiles, by the unit it is dealt with as; and,
//! once all of them are read, which units stay in place and why.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::super::marketplace;
use super::super::only_readme::{self, Plugin, Rules};
use super::super::quarantine::Noted;
use super::super::unit::{Unit, Units};
use super::reading::Read;
use super::{JUDGED, REFERENCED, Survey, is_judges};
use crate::core::fsutil;
use crate::core::scan::opinion::JUDGE_SUSPICIOUS;
use crate::core::scan::{self, Finding, Place, Severity, Ties};

#[derive(Default)]
pub struct Gathered {
    survey: Survey,
    /// What settings and servers name, and by which file.
    references: BTreeMap<PathBuf, PathBuf>,
    ties: Ties,
    /// The dangers in each file, and what a judge thinks odd.
    found: Rules,
}

impl Gathered {
    /// Adds what was found in `profile`, read from its `places`.
    pub fn add(&mut self, read: Read, places: &[Place], profile: &Path, home: &Path) {
        let Read {
            mut report,
            unjudged,
        } = read;
        self.references.append(&mut report.references);
        self.ties.append(std::mem::take(&mut report.ties));
        self.survey.cautions += report.cautions().count();
        self.survey.unjudged += unjudged;
        for found in report.findings.iter().filter(|it| is_against(it)) {
            let rules = self.found.entry(found.file.clone()).or_default();
            rules.insert(found.rule.id);
        }
        let mut dangers = report.dangers().peekable();
        if dangers.peek().is_none() {
            return;
        }
        let units = Units::of(places, profile, home);
        dangers.for_each(|found| self.sort(found, &units, profile));
    }

    /// One danger noted in its unit.
    fn sort(&mut self, found: &Finding, units: &Units, profile: &Path) {
        let survey = &mut self.survey;
        match units.unit(&found.file) {
            Unit::Move { unit, within } => {
                let moving = survey.moves.entry(unit).or_default();
                moving.within = within;
                moving.profile = profile.to_path_buf();
                moving.note(found);
            }
            Unit::Tell(file) => survey.told.entry(file).or_default().push(found.into()),
            Unit::Held(unit, why) => {
                survey.held.insert(unit.clone(), why);
                survey.told.entry(unit).or_default().push(found.into());
            }
        }
    }

    /// Decided once per unit, after all profiles (some places are shared).
    pub fn decided(mut self, home: &Path, profiles: &[PathBuf]) -> Survey {
        self.hold_referenced(home);
        self.hold_readmes(profiles);
        self.leave_held();
        hold_judged(&mut self.survey);
        self.survey
    }

    /// What settings name stays: a harmless helper anywhere inside a folder
    /// would move with it.
    fn hold_referenced(&mut self, home: &Path) {
        let survey = &mut self.survey;
        for unit in survey.moves.keys().chain(survey.told.keys()) {
            let real = real(unit);
            let source = self
                .references
                .range(real.clone()..)
                .next()
                .filter(|(target, _)| target.starts_with(&real));
            if let Some((_, settings)) = source {
                let name = scan::escaped(&fsutil::tilde(settings, home));
                let why = format!("{REFERENCED}{name}");
                survey.held.insert(unit.clone(), why);
            }
        }
    }

    /// A plugin with a danger in its README alone stays, where no agent is
    /// sent to that page.
    fn hold_readmes(&mut self, profiles: &[PathBuf]) {
        let Survey { moves, held, .. } = &mut self.survey;
        for unit in moves.keys() {
            let root = real(unit);
            let doubts = self.ties.readmes.of(&root);
            if held.contains_key(unit) || doubts.is_none() {
                continue;
            }
            let plugin = Plugin {
                root: &root,
                found: &self.found,
                doubts,
                outside: &self.ties.outside(&root),
                listed_plainly: marketplace::gives_nothing(profiles, &root),
            };
            if let Ok(why) = only_readme::stays(&plugin) {
                held.insert(unit.clone(), why.to_string());
            }
        }
    }

    /// What stays is only told of; of the rest, what is said from outside.
    fn leave_held(&mut self) {
        let Survey {
            moves, told, held, ..
        } = &mut self.survey;
        moves.retain(|unit, moving| {
            if held.contains_key(unit) || judge_only(&moving.found) {
                let told = told.entry(unit.clone()).or_default();
                told.append(&mut moving.found);
                return false;
            }
            moving.outside = self.ties.outside(&real(unit));
            true
        });
    }
}

/// Says of what only the judge found that it was the judge.
fn hold_judged(survey: &mut Survey) {
    for (unit, found) in &survey.told {
        if judge_only(found) {
            let why = survey.held.entry(unit.clone()).or_default();
            if !why.is_empty() {
                why.push_str("; ");
            }
            why.push_str(JUDGED);
        }
    }
}

/// Whether `found` speaks for moving the unit it is in: a danger, or what a
/// judge thinks odd.
fn is_against(found: &Finding) -> bool {
    found.rule.severity == Severity::Danger || found.rule.id == JUDGE_SUSPICIOUS.id
}

fn judge_only(found: &[Noted]) -> bool {
    !found.is_empty() && found.iter().all(is_judges)
}

fn real(unit: &Path) -> PathBuf {
    unit.canonicalize().unwrap_or_else(|_| unit.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scan::{Report, STOPPED, UNOPENED};

    #[test]
    fn what_every_profile_finds_against_a_unit_is_kept_by_its_file() {
        let found = |file: &str, rule| Finding {
            file: file.into(),
            line: 0,
            rule,
            excerpt: String::new(),
            sha256: None,
        };
        let mut gathered = Gathered::default();
        for finding in [
            found("/p/a", &STOPPED),
            found("/p/b", &JUDGE_SUSPICIOUS),
            found("/p/c", &UNOPENED),
            found("/p/a", &JUDGE_SUSPICIOUS),
        ] {
            let report = Report {
                findings: vec![finding],
                ..Report::default()
            };
            let read = Read {
                report,
                unjudged: 1,
            };
            gathered.add(read, &[], Path::new("/h/.claude"), Path::new("/h"));
        }
        let ids = |rules: &[&'static scan::Rule]| rules.iter().map(|rule| rule.id).collect();
        let expected: Rules = [
            ("/p/a".into(), ids(&[&STOPPED, &JUDGE_SUSPICIOUS])),
            ("/p/b".into(), ids(&[&JUDGE_SUSPICIOUS])),
        ]
        .into();
        assert_eq!(gathered.found, expected, "a caution of a rule is none");
        assert_eq!(gathered.survey.unjudged, 4);
    }

    /// Settings that name a file of the plugin hold it with their own words,
    /// also where its README alone would.
    #[test]
    fn what_settings_name_is_held_for_that_though_only_its_readme_is_a_danger() {
        let here = tempfile::tempdir().unwrap();
        let home = here.path().canonicalize().unwrap();
        let plugins = home.join(".claude/plugins");
        let root = plugins.join("cache/m/p/1.0.0");
        let write = |path: PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(root.join("README.md"), "One.\n");
        let known = serde_json::json!({"m": {"installLocation": home.join("list.json")}});
        write(plugins.join("known_marketplaces.json"), &known.to_string());
        write(home.join("list.json"), r#"{"plugins": [{"name": "p"}]}"#);
        let held = |references: BTreeMap<PathBuf, PathBuf>| {
            let mut gathered = Gathered {
                references,
                found: [(root.join("README.md"), ["fetch-run"].into())].into(),
                ..Gathered::default()
            };
            gathered.ties.readmes.note(&root);
            let moves = &mut gathered.survey.moves;
            moves.entry(root.clone()).or_default();
            let survey = gathered.decided(&home, &[home.join(".claude")]);
            survey.held[&root].clone()
        };
        assert_eq!(held([].into()), only_readme::OnlyReadme.to_string());
        let named = (root.join("run.sh"), home.join(".claude/settings.json"));
        let why = held([named].into());
        assert_eq!(why, "referenced by ~/.claude/settings.json");
    }
}
