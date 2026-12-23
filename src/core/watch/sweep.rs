//! One run of the watch over every profile of every agent: what each reads
//! by itself (a project's own is read when an agent starts there), checked
//! and, where a judge is set, judged; then unreferenced units with rule dangers moved away.
//! The survey moves nothing, so it is also what a person is shown first.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use super::quarantine::{self, Noted};
use super::recheck::{self, Now};
use super::unit::{Unit, Units, movable};
use crate::core::agent::AgentKind;
use crate::core::scan::judge::Model;
use crate::core::scan::opinion::{self, Budget};
use crate::core::scan::{self, Bases, Finding, Outside, Place, Ties, Trusted};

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

/// What each profile's agent reads by itself, each place once: a folder
/// or file several profiles name, by one name or through a link, is read
/// in one of them only, so a run reads the union of the places and no
/// more. Of the names, one that is no link is taken where there is one:
/// what it holds can be moved by it, never through a link.
pub fn places(watched: &[Watched], home: &Path) -> Vec<(Watched, Vec<Place>)> {
    let all: Vec<Vec<(PathBuf, bool, Place)>> = watched
        .iter()
        .map(|each| {
            let places = each
                .agent
                .instructions()
                .instructions(&each.profile, home, home);
            places.into_iter().map(real).collect()
        })
        .collect();
    // Who reads each real place: the first plain name, else the first.
    let mut readers: HashMap<&Path, (usize, usize, bool)> = HashMap::new();
    for (profile, places) in all.iter().enumerate() {
        for (at, (key, plain, _)) in places.iter().enumerate() {
            let reader = readers.entry(key).or_insert((profile, at, *plain));
            if *plain && !reader.2 {
                *reader = (profile, at, true);
            }
        }
    }
    let read = |profile: usize, at: usize, key: &Path| {
        readers
            .get(key)
            .is_some_and(|reader| (reader.0, reader.1) == (profile, at))
    };
    let each = watched.iter().zip(all.iter()).enumerate();
    each.map(|(profile, (watched, places))| {
        let mine = places.iter().enumerate();
        let mine = mine.filter(|(at, (key, ..))| read(profile, *at, key));
        let mine = mine.map(|(_, (_, _, place))| place.clone());
        (watched.clone(), mine.collect())
    })
    .collect()
}

/// `place` by its real path, and whether that is its name (no link on the
/// way); one not there by its name.
fn real(place: Place) -> (PathBuf, bool, Place) {
    let named = match &place {
        Place::File(path) | Place::Tree(path) => path,
    };
    match named.canonicalize() {
        Ok(real) => {
            let plain = &real == named;
            (real, plain, place)
        }
        Err(_) => (named.clone(), true, place),
    }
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

/// A unit to move: what was found in it, the folder it must stay inside
/// when it is moved, and the profile it was read in.
#[derive(Debug, Default)]
pub struct Moving {
    pub found: Vec<Noted>,
    /// The SHA-256 of each file something was found in, as it was read
    /// then; none of one that could not be.
    pub hashes: BTreeMap<PathBuf, String>,
    pub within: PathBuf,
    pub profile: PathBuf,
    /// What the files outside it said of how those in it are read.
    pub outside: Outside,
}

impl Moving {
    /// One more danger in it. A file read twice keeps its first hash: where
    /// it changed in between, what was found first may be gone from it, so
    /// it is not as it was found.
    fn note(&mut self, found: &Finding) {
        if let Some(sha256) = &found.sha256 {
            let first = self.hashes.entry(found.file.clone());
            first.or_insert_with(|| sha256.clone());
        }
        self.found.push(found.into());
    }
}

/// What a run would do.
#[derive(Debug, Default)]
pub struct Survey {
    /// Each unit to move.
    pub moves: BTreeMap<PathBuf, Moving>,
    /// Each file or unit only told of, with what was found in it.
    pub told: BTreeMap<PathBuf, Vec<Noted>>,
    /// Why a danger was left in place, where there is a specific reason.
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
    let mut references = BTreeMap::new();
    let mut ties = Ties::default();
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
        references.append(&mut report.references);
        ties.append(std::mem::take(&mut report.ties));
        match judges(&each) {
            Some(Ok(judge)) => {
                let time = until.saturating_duration_since(Instant::now());
                let budget = Budget {
                    files: None,
                    time: Some(time),
                    at_once: Budget::ALL.at_once,
                    apart: false,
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
            let noted = || Noted::from(found);
            match units.unit(&found.file) {
                Unit::Move { unit, within } => {
                    let moving = survey.moves.entry(unit).or_default();
                    moving.within = within;
                    moving.profile.clone_from(&each.profile);
                    moving.note(found);
                }
                Unit::Tell(file) => survey.told.entry(file).or_default().push(noted()),
                Unit::Held(unit, why) => {
                    survey.held.insert(unit.clone(), why);
                    survey.told.entry(unit).or_default().push(noted());
                }
            }
        }
    }
    // Decide once per unit, after all profiles (some places are shared).
    // A harmless helper anywhere inside a folder would move with it.
    for unit in survey.moves.keys().chain(survey.told.keys()) {
        let real = unit.canonicalize().unwrap_or_else(|_| unit.clone());
        let source = references
            .range(real.clone()..)
            .next()
            .filter(|(target, _)| target.starts_with(&real));
        if let Some((_, settings)) = source {
            let name = crate::core::fsutil::tilde(settings, home);
            survey.held.insert(
                unit.clone(),
                format!("referenced by {}", scan::escaped(&name)),
            );
        }
    }
    survey.moves.retain(|unit, moving| {
        if survey.held.contains_key(unit) || judge_only(&moving.found) {
            survey
                .told
                .entry(unit.clone())
                .or_default()
                .append(&mut moving.found);
            return false;
        }
        let real = unit.canonicalize().unwrap_or_else(|_| unit.clone());
        moving.outside = ties.outside(&real);
        true
    });
    for (unit, found) in &survey.told {
        if judge_only(found) {
            let why = survey.held.entry(unit.clone()).or_default();
            if !why.is_empty() {
                why.push_str("; ");
            }
            why.push_str(JUDGED);
        }
    }
    survey
}

/// Why what only the judge finds stays in place.
pub(super) const JUDGED: &str = "the judge thinks this is dangerous";

fn judge_only(found: &[Noted]) -> bool {
    !found.is_empty() && found.iter().all(is_judges)
}

/// Whether the judge found it, no rule.
pub(super) fn is_judges(noted: &Noted) -> bool {
    noted.rule == opinion::JUDGE_MALICIOUS.id
}

/// Read-only snapshot of the last run, separate from restorable manifests.
pub type Left = Vec<(PathBuf, String)>;
const LEFT: &str = "watch-left.json";

pub fn left(config_dir: &Path) -> Left {
    scan::store::load(config_dir, LEFT)
}

pub fn remember(config_dir: &Path, survey: &Survey, done: &Done) -> anyhow::Result<()> {
    let mut left: Left = survey
        .told
        .keys()
        .map(|path| {
            let why = survey
                .held
                .get(path)
                .cloned()
                .unwrap_or_else(|| "part of the agent's setup".into());
            (path.clone(), why)
        })
        .collect();
    left.extend_from_slice(&done.failed);
    scan::store::save(config_dir, LEFT, &left)
}

/// What a run did.
#[derive(Debug, Default)]
pub struct Done {
    /// The id each unit was moved by.
    pub moved: Vec<(String, PathBuf)>,
    /// What could not be moved, and why: it is told of instead.
    pub failed: Vec<(PathBuf, String)>,
    /// What was changed, trusted or deleted since it was found, and holds
    /// no danger now: left as it is.
    pub harmless: Vec<PathBuf>,
}

/// Each unit of `survey` moved into the quarantine, where it still may be:
/// what became a link since the survey is left, and so is what holds no
/// danger any more.
pub fn apply(config_dir: &Path, home: &Path, survey: &Survey, now: SystemTime) -> Done {
    let mut done = Done::default();
    for (unit, moving) in &survey.moves {
        let found = match recheck::again(config_dir, home, unit, moving) {
            Now::Dangerous(found) => found,
            Now::Unsure(why) => {
                done.failed.push((unit.clone(), why));
                continue;
            }
            Now::Harmless => {
                done.harmless.push(unit.clone());
                continue;
            }
        };
        if let Err(why) = movable(&moving.within, unit) {
            done.failed.push((unit.clone(), why));
            continue;
        }
        match quarantine::put(config_dir, unit, &found, &moving.profile, now) {
            Ok(id) => done.moved.push((id, unit.clone())),
            Err(error) => done.failed.push((unit.clone(), format!("{error:#}"))),
        }
    }
    done
}

#[cfg(test)]
mod tests;
