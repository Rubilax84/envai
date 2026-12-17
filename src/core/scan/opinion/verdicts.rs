//! What a judge said, as findings, and kept for the bytes it judged so
//! that a file is asked about once.

use std::path::Path;

use super::super::judge::{Kind, Sample, Verdict};
use super::super::memo::Verdicts;
use super::super::{Finding, shown, whole};
use super::asking::Outcome;
use super::{JUDGE_MALICIOUS, JUDGE_SUSPICIOUS, JUDGE_UNAVAILABLE};

/// What came of each sample as findings, each verdict kept in `verdicts`
/// under the judge `id`; how many files wait for a later question.
pub(super) fn recorded(
    outcomes: Vec<(&Sample, Outcome)>,
    verdicts: &mut Verdicts,
    id: &str,
    found: &mut Vec<Finding>,
) -> usize {
    let mut later = 0;
    for (sample, outcome) in outcomes {
        let file = sample.file.as_path();
        match outcome {
            Outcome::Judged(verdict) => {
                found.extend(finding(file, &sample.sha256, &verdict));
                verdicts.keep(&sample.sha256, id, verdict);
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
    later
}

/// What judges said before of `file` as it hashes to `sha256`.
pub fn cached(file: &Path, sha256: &str, config_dir: &Path) -> Vec<Finding> {
    let verdicts = Verdicts::load(config_dir);
    let said = verdicts.all_of(sha256).into_iter();
    said.filter_map(|verdict| finding(file, sha256, verdict))
        .collect()
}

/// A verdict as a finding: none for a safe file.
pub(super) fn finding(file: &Path, sha256: &str, verdict: &Verdict) -> Option<Finding> {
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
