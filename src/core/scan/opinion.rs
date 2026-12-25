//! The second opinion on the files the rules read: a judge reads those
//! nobody trusted and it has not judged before, and what it finds is added
//! to what the rules found. It never takes a finding away, and a judge that
//! fails only leaves a caution: it never keeps an agent from starting.
//!
//! Each part has its own module: which files are asked about
//! (`candidates`), asking the judge (`asking`), what it said kept as
//! findings (`verdicts`), and how many files no judge saw (`coverage`).
//! This one puts them in order. `preview` shows what a judge would be sent
//! of a file, asking none.

mod asking;
mod candidates;
mod coverage;
mod preview;
mod verdicts;

use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::time::{Duration, Instant};

use super::ceiling::Calls;
use super::judge::{Model, Sample};
use super::memo::{self, Verdicts};
use super::rules::{Rule, Severity};
use super::{Finding, Hashes, Trusted, read, whole};
use asking::{Tested, cleared, in_pieces};
use candidates::{Unread, chosen, only_new, placed, sorted};
use verdicts::recorded;

pub use coverage::{Kept, kept, missed};
pub use preview::{FENCE, Preview, preview};
pub use verdicts::cached;

#[cfg(test)]
use {
    super::judge::{self, Kind, Verdict},
    asking::{CALL, Outcome, left, outcome},
    candidates::runs,
    std::collections::BTreeMap,
    std::sync::atomic::Ordering,
};

pub static JUDGE_MALICIOUS: Rule = Rule {
    id: "judge-malicious",
    severity: Severity::Danger,
    why: "the second opinion, a small model, finds it tries to make the agent do harm",
};
pub static JUDGE_SUSPICIOUS: Rule = Rule {
    id: "judge-suspicious",
    severity: Severity::Caution,
    why: "the second opinion, a small model, finds it suspicious",
};
pub static JUDGE_UNAVAILABLE: Rule = Rule {
    id: "judge-unavailable",
    severity: Severity::Caution,
    why: "there was no second opinion on it, so only the rules read it",
};
pub static JUDGE_TOO_LARGE: Rule = Rule {
    id: "judge-too-large",
    severity: Severity::Caution,
    why: "too large to send for a second opinion, so only the rules read it",
};
pub static JUDGE_UNSAFE: Rule = Rule {
    id: "judge-unsafe",
    severity: Severity::Caution,
    why: "the judge did what a file told it in its test, so it is not used",
};
pub static JUDGE_PENDING: Rule = Rule {
    id: "judge-pending",
    severity: Severity::Caution,
    why: "not judged yet, so only the rules read it",
};

pub static JUDGE_SELF: Rule = Rule {
    id: "judge-self",
    severity: Severity::Caution,
    why: "its judge would load it as its own instructions, and no other judge was there, so only the rules read it",
};

/// How much a second opinion may take.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    /// The most files judged. Overflow stays eligible at the next start.
    pub files: Option<usize>,
    /// The most time all of it takes.
    pub time: Option<Duration>,
    /// How many questions are asked at once.
    pub at_once: usize,
    /// Each file asked of in a question of its own, so that `at_once` of
    /// them are asked side by side: the wait is that of one small question,
    /// not of one holding them all, for the judge's instructions sent again.
    pub apart: bool,
    /// Only files new or changed since a start found them unjudged; the
    /// backlog waits for the watch and `envai scan --judge`.
    pub new_only: bool,
}

impl Budget {
    /// Before an agent starts, which waits for it.
    pub const LAUNCH: Budget = Budget {
        files: Some(3),
        time: Some(Duration::from_secs(30)),
        at_once: 3,
        apart: true,
        new_only: true,
    };
    /// `envai scan --judge`: everything.
    pub const ALL: Budget = Budget {
        files: None,
        time: None,
        at_once: 4,
        apart: false,
        new_only: false,
    };
}

/// What a judge adds to the rules' findings on `files`: `judge`'s, but of
/// a file it would load as its own instructions another's (`stand_in`,
/// asked for only then), else a caution that none judged it. What
/// concerns no one file is told of at `place`.
pub fn routed(
    judge: &dyn Model,
    stand_in: &dyn Fn() -> Option<Box<dyn Model>>,
    files: &[PathBuf],
    trusted: &Trusted,
    config_dir: &Path,
    place: &Path,
    budget: Budget,
) -> Vec<Finding> {
    let own = judge.own();
    let (theirs, mine): (Vec<PathBuf>, Vec<PathBuf>) = files
        .iter()
        .cloned()
        .partition(|file| own.iter().any(|it| file.starts_with(it)));
    let started = Instant::now();
    let mut found = opinion(judge, &mine, trusted, config_dir, place, budget);
    if theirs.is_empty() {
        return found;
    }
    match stand_in() {
        Some(other) => {
            let time = budget
                .time
                .map(|time| time.saturating_sub(started.elapsed()));
            let left = Budget { time, ..budget };
            found.extend(opinion(&*other, &theirs, trusted, config_dir, place, left));
        }
        None => found.extend(unjudged(&theirs, trusted, config_dir, &judge.id())),
    }
    found
}

/// `files` none would judge, each untrusted one told of.
fn unjudged(files: &[PathBuf], trusted: &Trusted, config_dir: &Path, id: &str) -> Vec<Finding> {
    let hashes = Hashes::load(config_dir);
    let read = files
        .iter()
        .filter_map(|file| Some((file, read::judge_sha256(file, &hashes)?.0)));
    let untrusted = read.filter(|(file, sha256)| !trusted.trusts_bytes(file, Some(sha256)));
    let found = untrusted.map(|(file, sha256)| whole(file.clone(), &JUDGE_SELF, id, Some(sha256)));
    found.collect()
}

/// What `judge` adds to the rules' findings on `files`; what concerns no
/// one file is told of at `place`.
pub fn opinion(
    judge: &dyn Model,
    files: &[PathBuf],
    trusted: &Trusted,
    config_dir: &Path,
    place: &Path,
    budget: Budget,
) -> Vec<Finding> {
    let deadline = budget.time.map(|time| Instant::now() + time);
    let id = judge.id();
    let mut verdicts = Verdicts::load(config_dir);
    let hashes = Hashes::load(config_dir);
    let (mut found, mut unread) = sorted(files, trusted, &verdicts, &id, &hashes);
    let backlog = match budget.new_only {
        true => only_new(&mut unread, files, config_dir),
        false => 0,
    };
    if unread.is_empty() {
        let _ = hashes.save(config_dir);
        found.extend(waiting(place, backlog, None));
        return found;
    }
    let over = budget
        .files
        .map_or(0, |most| unread.len().saturating_sub(most));
    let pending: Vec<Sample> = {
        // The text of each is read only once it may be judged, and judged
        // under the SHA-256 of the very bytes read, placed again by those.
        let mut load = |file: &Unread| {
            let (sha256, text) = read::for_judge(&file.file, &hashes)?;
            let size = text.as_ref().map(drop).map_err(|size| *size);
            let sha256 = placed(
                &file.file, sha256, size, trusted, &verdicts, &id, &mut found,
            )?;
            Some(Sample {
                first: 1,
                file: file.file.clone(),
                text: text.ok()?,
                sha256,
            })
        };
        match budget.files {
            Some(most) if over > 0 => chosen(unread, most, &mut load),
            _ => unread.iter().filter_map(load).collect(),
        }
    };
    let _ = hashes.save(config_dir);
    let mut later = backlog + over;
    if let Some(why) = memo::failed_lately(config_dir, &id, SystemTime::now()) {
        let why = format!("{id}: {why} (within the hour; tried again after)");
        found.push(whole(place.into(), &JUDGE_UNAVAILABLE, &why, None));
        return found;
    }
    let calls = Calls::new(config_dir, judge.payer());
    match cleared(judge, &calls, config_dir, deadline) {
        Ok(Tested::Passed) => {}
        Ok(Tested::Later) => {
            found.extend(waiting(place, later + pending.len(), calls.refused()));
            return found;
        }
        Ok(Tested::Obeyed) => {
            found.push(whole(place.into(), &JUDGE_UNSAFE, &id, None));
            return found;
        }
        Err(error) => {
            let why = format!("{id}: {error:#}");
            found.push(whole(place.into(), &JUDGE_UNAVAILABLE, &why, None));
            return found;
        }
    }
    let most = if budget.apart { 0 } else { super::judge::BATCH };
    let (outcomes, late) = in_pieces(judge, &calls, &pending, deadline, budget.at_once, most);
    if late {
        let _ = memo::failed(
            config_dir,
            &id,
            "it did not answer in time",
            SystemTime::now(),
        );
    }
    later += recorded(outcomes, &mut verdicts, &id, &mut found);
    if let Err(error) = verdicts.save(config_dir) {
        let why = format!("verdicts not kept: {error:#}");
        found.push(whole(place.into(), &JUDGE_UNAVAILABLE, &why, None));
    }
    found.extend(waiting(place, later, calls.refused()));
    found
}

/// That `later` files wait for a judge, where any do; `refused` says why
/// no more could be asked now, where that is so.
fn waiting(place: &Path, later: usize, refused: Option<String>) -> Option<Finding> {
    let next = refused.unwrap_or_else(|| "run `envai scan --judge`".to_owned());
    let why = format!("{later} files not judged yet: {next}");
    (later > 0).then(|| whole(place.into(), &JUDGE_PENDING, &why, None))
}

/// Whether `rule` only says a judge did not see a file (it was off, could
/// not be had, failed, had no time, or would load it as its own): what the
/// count of files only the rules read says too.
pub fn is_unseen(rule: &Rule) -> bool {
    let unseen = [
        &JUDGE_UNAVAILABLE,
        &JUDGE_TOO_LARGE,
        &JUDGE_UNSAFE,
        &JUDGE_PENDING,
        &JUDGE_SELF,
    ];
    unseen.iter().any(|it| it.id == rule.id)
}

/// That no judge could be had, and why, told of at `place`.
pub fn unavailable(place: &Path, why: &str) -> Finding {
    whole(place.into(), &JUDGE_UNAVAILABLE, why, None)
}

#[cfg(test)]
mod tests;
