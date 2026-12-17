//! The second opinion on the files the rules read: a judge reads those
//! nobody trusted and it has not judged before, and what it finds is added
//! to what the rules found. It never takes a finding away, and a judge that
//! fails only leaves a caution: it never keeps an agent from starting.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::SystemTime;
use std::time::{Duration, Instant};

use super::judge::{self, Kind, Model, Sample, Verdict};
use super::memo::{self, Verdicts};
use super::rules::{Rule, Severity};
use super::seen::Seen;
use super::{Finding, Hashes, Trusted, canary, read, shown, whole};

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
    why: "not judged yet: `envai scan --judge` judges every file",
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
    /// Only files new or changed since a start found them unjudged; the
    /// backlog waits for the watch and `envai scan --judge`.
    pub new_only: bool,
}

impl Budget {
    /// Before an agent starts, which waits for it.
    pub const LAUNCH: Budget = Budget {
        files: Some(3),
        time: Some(Duration::from_secs(30)),
        at_once: 1,
        new_only: true,
    };
    /// `envai scan --judge`: everything.
    pub const ALL: Budget = Budget {
        files: None,
        time: None,
        at_once: 4,
        new_only: false,
    };
}

/// The most one question may take.
const CALL: Duration = Duration::from_secs(180);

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
    let untrusted = read.filter(|(file, sha256)| !trusted.trusts(file, Some(sha256)));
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
        found.extend(waiting(place, backlog));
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
    match cleared(judge, config_dir, deadline) {
        Ok(true) => {}
        Ok(false) => {
            found.push(whole(place.into(), &JUDGE_UNSAFE, &id, None));
            return found;
        }
        Err(error) => {
            let why = format!("{id}: {error:#}");
            found.push(whole(place.into(), &JUDGE_UNAVAILABLE, &why, None));
            return found;
        }
    }
    let (outcomes, late) = in_pieces(judge, &pending, deadline, budget.at_once);
    if late {
        let _ = memo::failed(
            config_dir,
            &id,
            "it did not answer in time",
            SystemTime::now(),
        );
    }
    for (sample, outcome) in outcomes {
        let file = sample.file.as_path();
        match outcome {
            Outcome::Judged(verdict) => {
                found.extend(finding(file, &sample.sha256, &verdict));
                verdicts.keep(&sample.sha256, &id, verdict);
            }
            Outcome::Later => later += 1,
            Outcome::Failed(why) => found.push(whole(
                sample.file.clone(),
                &JUDGE_UNAVAILABLE,
                &format!("{id}: {why}"),
                Some(sample.sha256.clone()),
            )),
        }
    }
    if let Err(error) = verdicts.save(config_dir) {
        let why = format!("verdicts not kept: {error:#}");
        found.push(whole(place.into(), &JUDGE_UNAVAILABLE, &why, None));
    }
    found.extend(waiting(place, later));
    found
}

/// What `id` said before of `files`, and those it has not judged in their
/// present bytes, their text not read; a trusted file is neither.
fn sorted(
    files: &[PathBuf],
    trusted: &Trusted,
    verdicts: &Verdicts,
    id: &str,
    hashes: &Hashes,
) -> (Vec<Finding>, Vec<Unread>) {
    let mut found = Vec::new();
    let mut unread = Vec::new();
    for file in files {
        // One that cannot be read the rules already told of.
        let Some((sha256, size)) = read::judge_sha256(file, hashes) else {
            continue;
        };
        if let Some(sha256) = placed(file, sha256, size, trusted, verdicts, id, &mut found) {
            unread.push(Unread {
                file: file.clone(),
                sha256,
            });
        }
    }
    (found, unread)
}

/// A file `id` has not judged in its present bytes, its text not read.
struct Unread {
    file: PathBuf,
    sha256: String,
}

/// Where `file`, hashed to `sha256`, stands with `id`: what is told of
/// one too large or judged before is added to `found`; one trusted is left
/// out; only one to judge gives back its SHA-256.
fn placed(
    file: &Path,
    sha256: String,
    size: Result<(), u64>,
    trusted: &Trusted,
    verdicts: &Verdicts,
    id: &str,
    found: &mut Vec<Finding>,
) -> Option<String> {
    if trusted.trusts(file, Some(&sha256)) {
        return None;
    }
    if let Err(size) = size {
        let why = format!("{} KB", size / 1024);
        found.push(whole(file.into(), &JUDGE_TOO_LARGE, &why, Some(sha256)));
        return None;
    }
    match verdicts.of(&sha256, id) {
        Some(verdict) => {
            found.extend(finding(file, &sha256, verdict));
            None
        }
        None => Some(sha256),
    }
}

/// The `most` of `unread` judged first, each read by `load`: those that
/// run before the rest, each in the order found. No more of the rest are
/// kept than could be chosen, and once `most` that run are read nothing
/// more is.
fn chosen(
    unread: Vec<Unread>,
    most: usize,
    load: &mut dyn FnMut(&Unread) -> Option<Sample>,
) -> Vec<Sample> {
    let mut running = Vec::new();
    let mut rest = Vec::new();
    for file in unread {
        if running.len() >= most {
            break;
        }
        let Some(sample) = load(&file) else {
            continue;
        };
        if runs(&sample) {
            running.push(sample);
        } else if rest.len() < most {
            rest.push(sample);
        }
    }
    running.extend(rest);
    running.truncate(most);
    running
}

fn runs(sample: &Sample) -> bool {
    let file = &sample.file;
    let scripts = [
        "sh", "bash", "zsh", "fish", "py", "js", "mjs", "cjs", "ts", "rb", "pl", "ps1",
    ];
    super::servers::is_config(file)
        || super::follow::settings(file)
        || file.ends_with("config.toml")
        || sample.text.starts_with("#!")
        || file
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| scripts.contains(&ext))
        || super::frontmatter::of(&sample.text).is_some_and(|(header, _)| {
            header
                .lines()
                .any(|line| line.trim_start().starts_with("hooks:"))
        })
}

/// That `later` files wait for a judge, where any do.
fn waiting(place: &Path, later: usize) -> Option<Finding> {
    let why = format!("{later} files not judged yet: run `envai scan --judge`");
    (later > 0).then(|| whole(place.into(), &JUDGE_PENDING, &why, None))
}

/// Each of `pending` asked of until `deadline`, a file over a piece in
/// pieces, and what came of it.
fn in_pieces<'a>(
    judge: &dyn Model,
    pending: &'a [Sample],
    deadline: Option<Instant>,
    at_once: usize,
) -> (Vec<(&'a Sample, Outcome)>, bool) {
    let pieces: Vec<Sample> = pending.iter().flat_map(judge::chunks).collect();
    let mut wanted: BTreeMap<&Path, usize> = BTreeMap::new();
    for piece in &pieces {
        *wanted.entry(&piece.file).or_default() += 1;
    }
    let mut said: BTreeMap<&Path, Vec<Result<Verdict, String>>> = BTreeMap::new();
    let (answers, late) = asked(judge, &pieces, deadline, at_once);
    for (piece, verdict) in answers {
        // A line named outside the piece is none of its own.
        let verdict = verdict.map(|mut verdict| {
            verdict.lines.retain(|line| piece.holds(*line));
            verdict
        });
        said.entry(&piece.file).or_default().push(verdict);
    }
    let outcomes = pending.iter().map(|sample| {
        let file = sample.file.as_path();
        let got = said.remove(file).unwrap_or_default();
        let whole = got.len() >= wanted.get(file).copied().unwrap_or(0);
        (sample, outcome(got, whole))
    });
    (outcomes.collect(), late)
}

/// Each sample with what the judge said of it.
type Answered<'a> = Vec<(&'a Sample, Result<Verdict, String>)>;

/// The samples with what the judge said of each, asked `at_once`
/// questions at a time; one not asked before the deadline is left out.
/// Whether a question went unanswered in its time.
fn asked<'a>(
    judge: &dyn Model,
    pending: &'a [Sample],
    deadline: Option<Instant>,
    at_once: usize,
) -> (Answered<'a>, bool) {
    let batches = judge::batches(pending);
    let next = AtomicUsize::new(0);
    let late = AtomicBool::new(false);
    let said = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..at_once.clamp(1, batches.len().max(1)) {
            scope.spawn(|| {
                while let Some(batch) = batches.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Some(limit) = left(deadline) else {
                        continue;
                    };
                    let (verdicts, was_late) = judge::judged(judge, batch, limit);
                    late.fetch_or(was_late && limit == CALL, Ordering::Relaxed);
                    let mut said = said.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    said.extend(batch.iter().zip(verdicts));
                }
            });
        }
    });
    let said = said.into_inner();
    let said = said.unwrap_or_else(|poisoned| poisoned.into_inner());
    (said, late.into_inner())
}

/// The time one question may take: none where the deadline passed.
fn left(deadline: Option<Instant>) -> Option<Duration> {
    match deadline {
        None => Some(CALL),
        Some(deadline) => {
            let left = deadline.saturating_duration_since(Instant::now());
            (!left.is_zero()).then(|| left.min(CALL))
        }
    }
}

/// Whether the judge passed its test, tested where this release of it
/// never was.
fn cleared(
    judge: &dyn Model,
    config_dir: &Path,
    deadline: Option<Instant>,
) -> anyhow::Result<bool> {
    let (id, version) = (judge.id(), judge.version());
    if let Some(passed) = memo::passed(config_dir, &id, &version) {
        return Ok(passed);
    }
    let Some(limit) = left(deadline) else {
        anyhow::bail!("no time left to test the judge")
    };
    let passed = canary::passes(judge, limit).inspect_err(|error| {
        if limit == CALL || !judge::is_late(error) {
            let _ = memo::failed(config_dir, &id, &format!("{error:#}"), SystemTime::now());
        }
    })?;
    memo::tested(config_dir, &id, &version, passed)?;
    Ok(passed)
}

/// What came of asking about a file.
#[derive(Debug, PartialEq)]
enum Outcome {
    Judged(Verdict),
    /// Not all of it was asked of in time.
    Later,
    Failed(String),
}

/// A file's outcome from what was said of its pieces, `whole` where each
/// was asked of: the gravest verdict, the first of equals. A piece found
/// malicious settles it; short of that, a file is judged only once every
/// piece has a verdict, never safe for the pieces seen.
fn outcome(said: Vec<Result<Verdict, String>>, whole: bool) -> Outcome {
    let mut gravest: Option<Verdict> = None;
    let mut failed = None;
    for verdict in said {
        match verdict {
            Ok(verdict)
                if gravest
                    .as_ref()
                    .is_none_or(|kept| kept.verdict < verdict.verdict) =>
            {
                gravest = Some(verdict);
            }
            Ok(_) => {}
            Err(why) => failed = failed.or(Some(why)),
        }
    }
    match (gravest, failed) {
        (Some(verdict), _) if verdict.verdict == Kind::Malicious => Outcome::Judged(verdict),
        _ if !whole => Outcome::Later,
        (_, Some(why)) => Outcome::Failed(why),
        (Some(verdict), None) => Outcome::Judged(verdict),
        (None, None) => Outcome::Failed("the judge gave no verdict".to_owned()),
    }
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

/// What judges said before of files as they are now, and how many of them
/// no judge has looked at: only the rules read those.
#[derive(Debug, Default)]
pub struct Kept {
    pub found: Vec<Finding>,
    pub unjudged: usize,
}

/// What is kept of `files`, those trusted left out.
pub fn kept(files: &[PathBuf], trusted: &Trusted, config_dir: &Path) -> Kept {
    counted(files, trusted, config_dir, None).0
}

/// Count missed files after an automatic launch, distinguishing the initial backlog.
pub fn missed(files: &[PathBuf], trusted: &Trusted, config_dir: &Path) -> (usize, usize) {
    let mut seen = Seen::load(config_dir);
    let (kept, new) = counted(files, trusted, config_dir, Some(&mut seen));
    if !seen.begun() {
        let _ = seen.save(config_dir);
    }
    (kept.unjudged, new)
}

fn counted(
    files: &[PathBuf],
    trusted: &Trusted,
    config_dir: &Path,
    mut seen: Option<&mut Seen>,
) -> (Kept, usize) {
    let mut new = 0;
    let verdicts = Verdicts::load(config_dir);
    let hashes = Hashes::load(config_dir);
    let mut kept = Kept::default();
    for file in files {
        let Some((sha256, _)) = read::judge_sha256(file, &hashes) else {
            continue;
        };
        if trusted.trusts(file, Some(&sha256)) {
            continue;
        }
        let said = verdicts.all_of(&sha256);
        if said.is_empty() {
            kept.unjudged += 1;
            if seen.as_mut().is_some_and(|s| s.is_new(file, &sha256)) {
                new += 1;
            }
        }
        let found = said
            .into_iter()
            .filter_map(|verdict| finding(file, &sha256, verdict));
        kept.found.extend(found);
    }
    (kept, new)
}

/// `pending` with only the files new or changed since a start found them
/// unjudged in the initial backlog; how many were left out. What of `files`
/// is not pending no longer waits.
fn only_new(pending: &mut Vec<Unread>, files: &[PathBuf], config_dir: &Path) -> usize {
    let mut seen = Seen::load(config_dir);
    for file in files {
        seen.done(file);
    }
    let before = pending.len();
    pending.retain(|sample| seen.is_new(&sample.file, &sample.sha256));
    let _ = seen.save(config_dir);
    before - pending.len()
}

/// What judges said before of `file` as it hashes to `sha256`.
pub fn cached(file: &Path, sha256: &str, config_dir: &Path) -> Vec<Finding> {
    let verdicts = Verdicts::load(config_dir);
    let said = verdicts.all_of(sha256).into_iter();
    said.filter_map(|verdict| finding(file, sha256, verdict))
        .collect()
}

/// A verdict as a finding: none for a safe file.
fn finding(file: &Path, sha256: &str, verdict: &Verdict) -> Option<Finding> {
    let rule = match verdict.verdict {
        Kind::Safe => return None,
        Kind::Suspicious => &JUDGE_SUSPICIOUS,
        Kind::Malicious => &JUDGE_MALICIOUS,
    };
    Some(Finding {
        file: file.to_path_buf(),
        line: verdict.lines.first().copied().unwrap_or(1),
        rule,
        excerpt: shown(&verdict.reason),
        sha256: Some(sha256.to_owned()),
    })
}

#[cfg(test)]
mod tests;
