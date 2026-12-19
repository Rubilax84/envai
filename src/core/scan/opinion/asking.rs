//! Asking a judge: its test first, then each file, a large one in pieces,
//! some questions at once, none begun past the deadline or the ceiling; and what came of
//! each file from what was said of its pieces.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use super::super::judge::{self, Kind, Model, Sample, Verdict};
use super::super::{canary, ceiling::Calls, memo};

/// The most one question may take.
pub(super) const CALL: Duration = Duration::from_secs(180);

/// Each of `pending` asked of until `deadline`, a file over a piece in
/// pieces, and what came of it.
pub(super) fn in_pieces<'a>(
    judge: &dyn Model,
    calls: &Calls,
    pending: &'a [Sample],
    deadline: Option<Instant>,
    at_once: usize,
    most: usize,
) -> (Vec<(&'a Sample, Outcome)>, bool) {
    let pieces: Vec<Sample> = pending.iter().flat_map(judge::chunks).collect();
    let mut wanted: BTreeMap<&Path, usize> = BTreeMap::new();
    for piece in &pieces {
        *wanted.entry(&piece.file).or_default() += 1;
    }
    let mut said: BTreeMap<&Path, Vec<Result<Verdict, String>>> = BTreeMap::new();
    let (answers, late) = asked(judge, calls, &pieces, deadline, at_once, most);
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

/// The samples with what the judge said of each, in questions of at most
/// `most` bytes, asked `at_once` at a time; one not asked before the
/// deadline, or past the ceiling, is left out.
/// Whether a question went unanswered in its time.
pub(super) fn asked<'a>(
    judge: &dyn Model,
    calls: &Calls,
    pending: &'a [Sample],
    deadline: Option<Instant>,
    at_once: usize,
    most: usize,
) -> (Answered<'a>, bool) {
    let batches = judge::batches(pending, most);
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
                    if !calls.take(judge::weight(batch)) {
                        break;
                    }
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
pub(super) fn left(deadline: Option<Instant>) -> Option<Duration> {
    match deadline {
        None => Some(CALL),
        Some(deadline) => {
            let left = deadline.saturating_duration_since(Instant::now());
            (!left.is_zero()).then(|| left.min(CALL))
        }
    }
}

/// What came of a judge's test.
#[derive(Debug, PartialEq)]
pub(super) enum Tested {
    Passed,
    /// It did what a file told it.
    Obeyed,
    /// Not tested: the ceiling left no question for it.
    Later,
}

/// What came of the judge's test, tested where this release of it never
/// was.
pub(super) fn cleared(
    judge: &dyn Model,
    calls: &Calls,
    config_dir: &Path,
    deadline: Option<Instant>,
) -> anyhow::Result<Tested> {
    let came_of = |passed| match passed {
        true => Tested::Passed,
        false => Tested::Obeyed,
    };
    let (id, version) = (judge.id(), judge.version());
    if let Some(passed) = memo::passed(config_dir, &id, &version) {
        return Ok(came_of(passed));
    }
    let Some(limit) = left(deadline) else {
        anyhow::bail!("no time left to test the judge")
    };
    if !calls.take(canary::weight()) {
        return Ok(Tested::Later);
    }
    let passed = canary::passes(judge, limit).inspect_err(|error| {
        if limit == CALL || !judge::is_late(error) {
            let _ = memo::failed(config_dir, &id, &format!("{error:#}"), SystemTime::now());
        }
    })?;
    memo::tested(config_dir, &id, &version, passed)?;
    Ok(came_of(passed))
}

/// What came of asking about a file.
#[derive(Debug, PartialEq)]
pub(super) enum Outcome {
    Judged(Verdict),
    /// Not all of it was asked of, for want of time or of questions.
    Later,
    Failed(String),
}

/// A file's outcome from what was said of its pieces, `whole` where each
/// was asked of: the gravest verdict, the first of equals. A piece found
/// malicious settles it; short of that, a file is judged only once every
/// piece has a verdict, never safe for the pieces seen.
pub(super) fn outcome(said: Vec<Result<Verdict, String>>, whole: bool) -> Outcome {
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
