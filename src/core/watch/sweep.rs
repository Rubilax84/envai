//! One run of the watch over every profile of every agent: what each reads
//! by itself (a project's own is read when an agent starts there), checked
//! and, where a judge is set, judged; then what holds a danger moved away.
//! The survey moves nothing, so it is also what a person is shown first.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use super::quarantine::{self, Noted};
use super::unit::{Unit, Units, movable};
use crate::core::agent::AgentKind;
use crate::core::scan::judge::Model;
use crate::core::scan::opinion::{self, Budget};
use crate::core::scan::{self, Bases, Place, Trusted};

/// A profile the watch reads.
#[derive(Debug, Clone)]
pub struct Watched {
    pub agent: AgentKind,
    pub profile: PathBuf,
}

/// The judge for a profile: none where it is off, why there is none where
/// it cannot be had.
pub type Judges<'a> = &'a dyn Fn(&Watched) -> Option<Result<Box<dyn Model>, String>>;
/// Who judges what a judge would load as its own, asked for only then.
pub type StandIn<'a> = &'a dyn Fn() -> Option<Box<dyn Model>>;

/// What each profile's agent reads by itself, each place once.
pub fn places(watched: &[Watched], home: &Path) -> Vec<(Watched, Vec<Place>)> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for each in watched {
        let all = each
            .agent
            .instructions()
            .instructions(&each.profile, home, home);
        let fresh: Vec<Place> = all
            .into_iter()
            .filter(|place| seen.insert(place.clone()))
            .collect();
        found.push((each.clone(), fresh));
    }
    found
}

/// The places there are, to start a run when one changes.
pub fn watch_paths(watched: &[Watched], home: &Path) -> Vec<PathBuf> {
    let all = places(watched, home)
        .into_iter()
        .flat_map(|(_, places)| places);
    let paths = all.map(|place| match place {
        Place::File(path) | Place::Tree(path) => path,
    });
    paths.filter(|path| path.exists()).collect()
}

/// A unit to move: what was found in it, and the folder it must stay
/// inside when it is moved.
#[derive(Debug, Default)]
pub struct Moving {
    pub found: Vec<Noted>,
    pub within: PathBuf,
}

/// What a run would do.
#[derive(Debug, Default)]
pub struct Survey {
    /// Each unit to move.
    pub moves: BTreeMap<PathBuf, Moving>,
    /// Each file or unit only told of, with what was found in it.
    pub told: BTreeMap<PathBuf, Vec<Noted>>,
    /// Why each unit told of that would have been moved was not.
    pub held: BTreeMap<PathBuf, String>,
    /// What only needs a look.
    pub cautions: usize,
    /// The files read that no judge has looked at: only the rules read them.
    pub unjudged: usize,
}

impl Survey {
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.told.is_empty()
    }
}

/// Every profile read, judged until `until` where a judge is set; nothing
/// moved.
pub fn survey(
    config_dir: &Path,
    home: &Path,
    watched: &[Watched],
    judges: Judges,
    stand_in: StandIn,
    until: Instant,
) -> Survey {
    let trusted = Trusted::load(config_dir);
    let mut survey = Survey::default();
    for (each, places) in places(watched, home) {
        if places.is_empty() {
            continue;
        }
        let bases = Bases {
            home: home.to_path_buf(),
            project: None,
            dirs: vec![each.profile.clone()],
        };
        let mut report = scan::scan(&places, &bases, config_dir).untrusted(&trusted);
        match judges(&each) {
            Some(Ok(judge)) => {
                let time = until.saturating_duration_since(Instant::now());
                let budget = Budget {
                    files: None,
                    time: Some(time),
                    at_once: Budget::ALL.at_once,
                    new_only: false,
                };
                let added = opinion::routed(
                    &*judge,
                    stand_in,
                    &report.read,
                    &trusted,
                    config_dir,
                    &each.profile,
                    budget,
                );
                report.findings.extend(added);
            }
            Some(Err(why)) => report
                .findings
                .push(opinion::unavailable(&each.profile, &why)),
            None => {}
        }
        survey.cautions += report.cautions().count();
        survey.unjudged += opinion::kept(&report.read, &trusted, config_dir).unjudged;
        let dangers: Vec<_> = report.dangers().collect();
        if dangers.is_empty() {
            continue;
        }
        let units = Units::of(&places, &each.profile, home);
        for found in dangers {
            let noted = Noted::from(found);
            match units.unit(&found.file) {
                Unit::Move { unit, within } => {
                    let moving = survey.moves.entry(unit).or_default();
                    moving.within = within;
                    moving.found.push(noted);
                }
                Unit::Tell(file) => survey.told.entry(file).or_default().push(noted),
                Unit::Held(unit, why) => {
                    survey.held.insert(unit.clone(), why);
                    survey.told.entry(unit).or_default().push(noted);
                }
            }
        }
    }
    survey
}

/// What a run did.
#[derive(Debug, Default)]
pub struct Done {
    /// The id each unit was moved by.
    pub moved: Vec<(String, PathBuf)>,
    /// What could not be moved, and why: it is told of instead.
    pub failed: Vec<(PathBuf, String)>,
}

/// Each unit of `survey` moved into the quarantine, where it still may be:
/// what became a link since the survey is left.
pub fn apply(config_dir: &Path, survey: &Survey, now: SystemTime) -> Done {
    let mut done = Done::default();
    for (unit, moving) in &survey.moves {
        if let Err(why) = movable(&moving.within, unit) {
            done.failed.push((unit.clone(), why));
            continue;
        }
        match quarantine::put(config_dir, unit, &moving.found, now) {
            Ok(id) => done.moved.push((id, unit.clone())),
            Err(error) => done.failed.push((unit.clone(), format!("{error:#}"))),
        }
    }
    done
}

#[cfg(test)]
mod tests;
