//! Training pairs from this account's sessions, a question and its answers
//! (`turns`) at a time. Training pairs the question with each answer (any of
//! them is an entry recall should find for it); the check pairs it with the
//! last one only, so every held-out question has one right passage.
//!
//! Transcripts are read one at a time through recall's own readers and the
//! pairs stream to the files, so memory holds one transcript and a hash per
//! question. A session's pairs go to train or to held-out by a hash of its
//! id (a subagent goes with its session), so a held-out session is never
//! trained on, in this run or a later one.

use std::collections::HashSet;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use anyhow::{Result, bail};
use sha2::{Digest, Sha256};

use super::pairs::{PairsDir, Split};
use super::turns::turns_of;
use crate::core::recall::TranscriptRef;

pub const HELD_OUT_PERCENT: u64 = 10;
/// tune.py's `MAX_STEPS` times `BATCH`: more would never be read.
pub const MAX_TRAIN_PAIRS: usize = 800 * 64;
pub const MAX_HELD_OUT_PAIRS: usize = 2000;
pub const MIN_TRAIN_PAIRS: usize = 2000;
/// Fewer and recall@5 moves by more than the margin by chance alone.
pub const MIN_HELD_OUT_PAIRS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mined {
    pub train: usize,
    pub held_out: usize,
    pub transcripts: usize,
}

impl Mined {
    pub fn enough(&self) -> Result<()> {
        if self.train < MIN_TRAIN_PAIRS || self.held_out < MIN_HELD_OUT_PAIRS {
            bail!(
                "{} pairs to train on and {} to check with; tuning needs at least {MIN_TRAIN_PAIRS} and {MIN_HELD_OUT_PAIRS}: come back after more sessions",
                self.train,
                self.held_out
            );
        }
        Ok(())
    }
}

pub fn split_of(session: &str) -> Split {
    let digest = Sha256::digest(session.as_bytes());
    let head = u64::from_be_bytes(digest[..8].try_into().expect("a sha256 has 8 bytes"));
    if head % 100 < HELD_OUT_PERCENT {
        Split::HeldOut
    } else {
        Split::Train
    }
}

pub fn mine(transcripts: &[TranscriptRef], pairs: &PairsDir) -> Result<Mined> {
    let mut train = pairs.writer(Split::Train)?;
    let mut held_out = pairs.writer(Split::HeldOut)?;
    let mut seen = HashSet::new();
    let mut read = 0;
    for transcript in transcripts {
        let split = split_of(&transcript.address.session);
        let (writer, cap) = match split {
            Split::Train => (&mut train, MAX_TRAIN_PAIRS),
            Split::HeldOut => (&mut held_out, MAX_HELD_OUT_PAIRS),
        };
        if writer.count() >= cap {
            continue;
        }
        let Ok(entries) = transcript.read() else {
            continue;
        };
        read += 1;
        for turn in turns_of(&entries) {
            if !seen.insert(hash(turn.question)) {
                continue;
            }
            let answers = match split {
                Split::Train => &turn.answers[..],
                Split::HeldOut => &turn.answers[turn.answers.len() - 1..],
            };
            for answer in answers.iter().take(cap.saturating_sub(writer.count())) {
                writer.write(turn.question, answer)?;
            }
        }
        if train.count() >= MAX_TRAIN_PAIRS && held_out.count() >= MAX_HELD_OUT_PAIRS {
            break;
        }
    }
    Ok(Mined {
        train: train.finish()?,
        held_out: held_out.finish()?,
        transcripts: read,
    })
}

/// The same question asked in many sessions is one pair: in-batch negatives
/// that equal the answer's own question teach the model nothing.
fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::recall::format::Format;
    use crate::core::recall::scope::Address;
    use crate::core::recall::tune::turns::tests::{A1, A2, Q1, answer, line};
    use std::path::Path;
    use std::time::SystemTime;

    #[test]
    fn the_split_is_fixed_by_the_session_and_holds_out_about_ten_percent() {
        assert_eq!(split_of("0a1b2c3d"), split_of("0a1b2c3d"));
        let held = (0..10_000)
            .filter(|n| split_of(&format!("{n:08x}")) == Split::HeldOut)
            .count();
        assert!((800..1200).contains(&held), "{held}");
        let a = (0..200)
            .map(|n| split_of(&format!("s{n}")))
            .collect::<Vec<_>>();
        let b = (0..200)
            .map(|n| split_of(&format!("s{n}")))
            .collect::<Vec<_>>();
        assert_eq!(a, b);
    }

    fn session_with(split: Split) -> String {
        (0..)
            .map(|n| format!("{n:08x}"))
            .find(|s| split_of(s) == split)
            .unwrap()
    }

    fn transcript(
        dir: &Path,
        session: &str,
        agent: Option<&str>,
        lines: &[String],
    ) -> TranscriptRef {
        let path = dir.join(format!("{session}-{}.jsonl", agent.unwrap_or("main")));
        std::fs::write(&path, lines.join("\n")).unwrap();
        TranscriptRef {
            path,
            profile: dir.to_path_buf(),
            modified: SystemTime::now(),
            address: Address {
                session: session.into(),
                agent: agent.map(Into::into),
            },
            format: Format::Claude,
        }
    }

    #[test]
    fn mining_splits_by_session_masks_and_dedupes() {
        let root = tempfile::tempdir().unwrap();
        let secret = concat!("ghp_", "abcdefghijklmnopqrstuvwxyz0123456789");
        let asked = format!("why is the token {secret} refused by the server");
        let chat = [
            line("user", &asked),
            answer(A1),
            line("user", Q1),
            answer(A2),
            answer(A1),
            line("user", Q1),
            answer(A1),
        ];
        let q2 = "where does the held-out session's question go";
        let brief = "a subagent's brief, long enough to be a question";
        let (train_id, held_id) = (session_with(Split::Train), session_with(Split::HeldOut));
        let transcripts = [
            transcript(root.path(), &train_id, None, &chat),
            transcript(
                root.path(),
                &held_id,
                None,
                &[line("user", q2), answer(A2), answer(A1)],
            ),
            transcript(
                root.path(),
                &held_id,
                Some("agent1"),
                &[line("user", brief), answer(A1)],
            ),
        ];
        let pairs = PairsDir::create(&root.path().join("pairs")).unwrap();
        let mined = mine(&transcripts, &pairs).unwrap();
        let want = Mined {
            train: 3,
            held_out: 2,
            transcripts: 3,
        };
        assert_eq!(
            mined, want,
            "train: every answer, Q1 once; held-out: the last answer"
        );

        let written = std::fs::read_to_string(pairs.path(Split::Train)).unwrap();
        assert!(!written.contains(secret), "{written}");
        assert!(written.contains("[masked]"), "{written}");
        assert!(
            !written.contains(q2) && !written.contains(brief),
            "held-out sessions are never trained on"
        );
        let held = pairs.read(Split::HeldOut).unwrap();
        let got: Vec<_> = held.iter().map(|p| (p.q.as_str(), p.p.as_str())).collect();
        assert_eq!(
            got,
            [(q2, A1), (brief, A1)],
            "a subagent goes with its session"
        );
    }

    #[test]
    fn too_few_pairs_to_train_or_to_check_refuse() {
        let enough = Mined {
            train: MIN_TRAIN_PAIRS,
            held_out: MIN_HELD_OUT_PAIRS,
            transcripts: 1,
        };
        assert!(enough.enough().is_ok());
        assert!(
            Mined {
                train: MIN_TRAIN_PAIRS - 1,
                ..enough
            }
            .enough()
            .is_err()
        );
        assert!(
            Mined {
                held_out: MIN_HELD_OUT_PAIRS - 1,
                ..enough
            }
            .enough()
            .is_err()
        );
    }
}
