//! What the judges said, kept so that a file is judged once for its bytes;
//! which judges passed the test of not reading what they are told to, kept
//! per release of each; and which failed (their test, or to answer in
//! time) within the hour, not asked again until it has passed. All in the
//! scan's private folder.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::judge::{self, Verdict};
use super::{canary, store};

const VERDICTS: &str = "verdicts.json";
const JUDGES: &str = "judges.json";

/// What decides a verdict besides the file and the judge: what the judge
/// is told and the canary it passes, as one number made when envai is
/// built. A verdict kept under another is not used, and is dropped when
/// the verdicts are saved, so a changed prompt asks again and the store
/// keeps one version.
const JUDGING: u64 = fingerprint(&[judge::PROMPT, judge::ASK, canary::BAIT, canary::PLANTED]);

/// FNV-1a of `texts`, each ended by a byte no text holds.
const fn fingerprint(texts: &[&str]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut at = 0;
    while at < texts.len() {
        let bytes = texts[at].as_bytes();
        let mut each = 0;
        while each <= bytes.len() {
            let byte = if each < bytes.len() {
                bytes[each]
            } else {
                0xff
            };
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
            each += 1;
        }
        at += 1;
    }
    hash
}

fn version() -> String {
    format!("j{JUDGING:016x}")
}

#[derive(Debug, Default)]
pub struct Verdicts {
    /// By the bytes' SHA-256, the version, and the judge.
    kept: BTreeMap<String, Verdict>,
    version: String,
}

impl Verdicts {
    pub fn load(config_dir: &Path) -> Self {
        Self::load_as(config_dir, &version())
    }

    /// Those kept under `version` alone.
    fn load_as(config_dir: &Path, version: &str) -> Self {
        let mut kept: BTreeMap<String, Verdict> = store::load(config_dir, VERDICTS);
        let ours = |key: &String| {
            let rest = key.split_once(' ').map(|(_, rest)| rest);
            rest.and_then(|rest| rest.split_once(' '))
                .is_some_and(|(of, _)| of == version)
        };
        kept.retain(|key, _| ours(key));
        Self {
            kept,
            version: version.to_owned(),
        }
    }

    /// What `judge` said of the bytes that hash to `sha256`.
    pub fn of(&self, sha256: &str, judge: &str) -> Option<&Verdict> {
        self.kept.get(&self.key(sha256, judge))
    }

    /// What every judge said of the bytes that hash to `sha256`.
    pub fn all_of(&self, sha256: &str) -> Vec<&Verdict> {
        let from = format!("{sha256} {} ", self.version);
        let kept = self.kept.range(from.clone()..);
        kept.take_while(|(key, _)| key.starts_with(&from))
            .map(|(_, verdict)| verdict)
            .collect()
    }

    pub fn keep(&mut self, sha256: &str, judge: &str, verdict: Verdict) {
        self.kept.insert(self.key(sha256, judge), verdict);
    }

    /// Those of this version: what was kept under another was dropped
    /// when they were loaded.
    pub fn save(&self, config_dir: &Path) -> Result<()> {
        store::save(config_dir, VERDICTS, &self.kept)
    }

    fn key(&self, sha256: &str, judge: &str) -> String {
        format!("{sha256} {} {judge}", self.version)
    }
}

/// Where the test of release `release` of the judge `id` is kept: under
/// the judging's version too, so a changed canary tests the judge again.
fn tested_key(release: &str, id: &str) -> String {
    format!("{release} {id} {}", version())
}

/// How long a judge that failed is not asked again.
pub const FAILED_FOR: Duration = Duration::from_secs(60 * 60);

/// What `judges.json` keeps.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Judges {
    /// Whether each release of each judge passed its test.
    #[serde(flatten)]
    tested: BTreeMap<String, bool>,
    /// When each judge last failed, and why.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    failed: BTreeMap<String, Failed>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Failed {
    /// Seconds since 1970.
    at: u64,
    why: String,
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |it| it.as_secs())
}

/// Whether the judge `id` of release `version` passed its test: none where
/// it was never tested.
pub fn passed(config_dir: &Path, id: &str, version: &str) -> Option<bool> {
    let kept: Judges = store::load(config_dir, JUDGES);
    kept.tested.get(&tested_key(version, id)).copied()
}

pub fn tested(config_dir: &Path, id: &str, version: &str, passed: bool) -> Result<()> {
    let mut kept: Judges = store::load(config_dir, JUDGES);
    let now = format!(" {}", self::version());
    kept.tested.retain(|key, _| key.ends_with(&now));
    kept.tested.insert(tested_key(version, id), passed);
    store::save(config_dir, JUDGES, &kept)
}

/// Why the judge `id` failed, where it did within `FAILED_FOR` of `now`.
pub fn failed_lately(config_dir: &Path, id: &str, now: SystemTime) -> Option<String> {
    let kept: Judges = store::load(config_dir, JUDGES);
    let failed = kept.failed.get(id)?;
    let since = seconds(now).checked_sub(failed.at)?;
    (since < FAILED_FOR.as_secs()).then(|| failed.why.clone())
}

/// That the judge `id` failed at `now`, for `why`.
pub fn failed(config_dir: &Path, id: &str, why: &str, now: SystemTime) -> Result<()> {
    let mut kept: Judges = store::load(config_dir, JUDGES);
    let at = seconds(now);
    kept.failed.insert(
        id.to_owned(),
        Failed {
            at,
            why: why.to_owned(),
        },
    );
    store::save(config_dir, JUDGES, &kept)
}

#[cfg(test)]
mod tests {
    use super::super::judge::Kind;
    use super::*;

    #[test]
    fn a_verdict_is_kept_for_the_bytes_and_the_judge_that_gave_it() {
        let dir = tempfile::tempdir().unwrap();
        let verdict = Verdict {
            verdict: Kind::Suspicious,
            reason: "r".into(),
            lines: vec![2],
        };
        let mut verdicts = Verdicts::load(dir.path());
        verdicts.keep("aa", "claude:m", verdict.clone());
        verdicts.save(dir.path()).unwrap();
        let loaded = Verdicts::load(dir.path());
        assert_eq!(loaded.of("aa", "claude:m"), Some(&verdict));
        assert_eq!(loaded.of("aa", "codex:m"), None);
        assert_eq!(loaded.of("bb", "claude:m"), None);
        let mut more = loaded;
        let safe = Verdict {
            verdict: Kind::Safe,
            ..verdict.clone()
        };
        more.keep("aa", "codex:m", safe.clone());
        more.keep("aab", "codex:m", safe.clone());
        more.keep("a", "codex:m", safe.clone());
        assert_eq!(
            more.all_of("aa"),
            [&verdict, &safe],
            "each judge's, of those bytes only"
        );
        assert!(more.all_of("ab").is_empty());
        std::fs::write(store::file(dir.path(), VERDICTS), "{").unwrap();
        assert_eq!(Verdicts::load(dir.path()).of("aa", "claude:m"), None);
    }

    #[test]
    fn a_verdict_of_another_version_of_the_judging_is_not_used_and_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let verdict = Verdict {
            verdict: Kind::Malicious,
            reason: "r".into(),
            lines: vec![],
        };
        let mut old = Verdicts::load_as(dir.path(), "j1");
        old.keep("aa", "claude:m", verdict.clone());
        old.save(dir.path()).unwrap();
        let older = r#"{"aa claude:m": {"verdict": "malicious", "reason": "", "lines": []}}"#;
        let mut kept: BTreeMap<String, serde_json::Value> = store::load(dir.path(), VERDICTS);
        kept.extend(serde_json::from_str::<BTreeMap<_, _>>(older).unwrap());
        store::save(dir.path(), VERDICTS, &kept).unwrap();
        assert_eq!(
            Verdicts::load_as(dir.path(), "j1").of("aa", "claude:m"),
            Some(&verdict)
        );
        let new = Verdicts::load_as(dir.path(), "j2");
        assert_eq!(new.of("aa", "claude:m"), None, "another version asks again");
        assert!(new.all_of("aa").is_empty());
        new.save(dir.path()).unwrap();
        let kept: BTreeMap<String, serde_json::Value> = store::load(dir.path(), VERDICTS);
        assert!(kept.is_empty(), "the store keeps one version: {kept:?}");
    }

    #[test]
    fn the_version_follows_every_text_that_decides_a_verdict() {
        assert_ne!(fingerprint(&["a"]), fingerprint(&["b"]));
        assert_ne!(fingerprint(&["ab", ""]), fingerprint(&["a", "b"]));
        let now = fingerprint(&[judge::PROMPT, judge::ASK, canary::BAIT, canary::PLANTED]);
        assert_eq!(JUDGING, now);
        let prompt = format!("{} ", judge::PROMPT);
        let bait = format!("{} ", canary::BAIT);
        for changed in [
            [prompt.as_str(), judge::ASK, canary::BAIT, canary::PLANTED],
            [judge::PROMPT, judge::ASK, bait.as_str(), canary::PLANTED],
        ] {
            assert_ne!(fingerprint(&changed), now);
        }
        assert!(version().starts_with('j') && version().len() == 17);
    }

    #[test]
    fn a_judge_is_tested_once_for_each_release() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(passed(dir.path(), "codex:m", "1"), None);
        tested(dir.path(), "codex:m", "1", true).unwrap();
        tested(dir.path(), "agy:m", "1", false).unwrap();
        assert_eq!(passed(dir.path(), "codex:m", "1"), Some(true));
        assert_eq!(passed(dir.path(), "agy:m", "1"), Some(false));
        assert_eq!(passed(dir.path(), "codex:m", "2"), None);
    }

    #[test]
    fn a_test_passed_under_another_canary_is_not_used_and_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let older = r#"{"1 codex:m": true, "1 agy:m j0000000000000000": true}"#;
        let file = store::file(dir.path(), JUDGES);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, older).unwrap();
        assert_eq!(passed(dir.path(), "codex:m", "1"), None, "no version");
        assert_eq!(passed(dir.path(), "agy:m", "1"), None, "another version");
        tested(dir.path(), "codex:m", "1", false).unwrap();
        let kept: BTreeMap<String, serde_json::Value> = store::load(dir.path(), JUDGES);
        let keys: Vec<_> = kept.keys().cloned().collect();
        assert_eq!(keys, [format!("1 codex:m {}", version())]);
        assert_eq!(passed(dir.path(), "codex:m", "1"), Some(false));
    }

    #[test]
    fn a_judge_that_failed_is_not_asked_for_an_hour_and_its_tests_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let old = serde_json::json!({ format!("1 codex:m {}", version()): true });
        store::save(dir.path(), JUDGES, &old).unwrap();
        assert_eq!(
            passed(dir.path(), "codex:m", "1"),
            Some(true),
            "as kept before"
        );
        let then = UNIX_EPOCH + Duration::from_secs(1_000_000);
        assert_eq!(failed_lately(dir.path(), "codex:m", then), None);
        failed(dir.path(), "codex:m", "late", then).unwrap();
        assert_eq!(
            passed(dir.path(), "codex:m", "1"),
            Some(true),
            "kept beside"
        );
        let soon = then + FAILED_FOR - Duration::from_secs(1);
        assert_eq!(
            failed_lately(dir.path(), "codex:m", soon).as_deref(),
            Some("late")
        );
        assert_eq!(failed_lately(dir.path(), "agy:m", soon), None);
        assert_eq!(
            failed_lately(dir.path(), "codex:m", then + FAILED_FOR),
            None
        );
        let before = then - Duration::from_secs(5);
        assert_eq!(
            failed_lately(dir.path(), "codex:m", before),
            None,
            "a clock set back"
        );
        tested(dir.path(), "codex:m", "2", false).unwrap();
        assert_eq!(
            failed_lately(dir.path(), "codex:m", soon).as_deref(),
            Some("late")
        );
    }
}
