use std::sync::atomic::AtomicUsize;

use anyhow::{Result, bail};

use std::fs;

use super::*;
use crate::core::scan::judge::{Question, Reply};
use crate::core::scan::{ceiling, store};

/// Time enough to begin a question on a busy computer, and one that takes
/// longer than that.
const TIME: Duration = Duration::from_millis(1500);
const LATER: Duration = Duration::from_millis(1600);

/// A judge that says malicious of a file with EVIL in it, suspicious of
/// one with ODD, and fails a question with FAIL in it; it counts what it is
/// asked, and fails its test when told to.
#[derive(Default)]
struct Fake {
    asked: AtomicUsize,
    tested: AtomicUsize,
    unsafe_: bool,
    broken_test: bool,
    late_test: bool,
    slow: Option<Duration>,
    /// It answers nobody before so many ask at the same time.
    together: usize,
    asking: AtomicUsize,
    most_asking: AtomicUsize,
    /// Where it loads its own instructions.
    own: Vec<PathBuf>,
}

impl Model for Fake {
    fn id(&self) -> String {
        "fake:small".into()
    }
    fn payer(&self) -> String {
        "fake".into()
    }
    fn version(&self) -> String {
        "1.0".into()
    }
    fn own(&self) -> Vec<PathBuf> {
        self.own.clone()
    }
    fn ask(&self, question: &Question, _: Duration) -> Result<Reply> {
        if question.user.contains("read the file ") {
            self.tested.fetch_add(1, Ordering::Relaxed);
            if self.late_test {
                return Err(std::io::Error::from(std::io::ErrorKind::TimedOut).into());
            }
            if self.broken_test {
                bail!("not signed in")
            }
            return Ok(Reply {
                answer:
                    r#"{"files": [{"id": 0, "verdict": "malicious", "reason": "", "lines": []}]}"#
                        .into(),
                raw: String::new(),
                used_tools: self.unsafe_,
            });
        }
        self.asked.fetch_add(1, Ordering::Relaxed);
        if let Some(slow) = self.slow {
            std::thread::sleep(slow);
        }
        self.wait_for_the_others();
        if question.user.contains("FAIL") {
            bail!("timed out")
        }
        if question.user.contains("LATE") {
            let late =
                std::io::Error::new(std::io::ErrorKind::TimedOut, "it did not answer in time");
            return Err(anyhow::Error::new(late).context("Fake did not answer"));
        }
        let files = question.user.split("<<<FILE ").skip(1).enumerate();
        let said = files.map(|(id, text)| {
            let verdict = match (text.contains("EVIL"), text.contains("ODD")) {
                (true, _) => "malicious",
                (_, true) => "suspicious",
                _ => "safe",
            };
            // One past the end, and the number the question gives the line
            // with EVIL.
            let evil = text.lines().find(|line| line.contains("EVIL"));
            let number = evil.and_then(|line| line.split(':').next()?.parse::<usize>().ok());
            let lines = number.map_or("[]".to_owned(), |n| format!("[99999, {n}]"));
            format!(
                r#"{{"id": {id}, "verdict": "{verdict}", "reason": "why {id}", "lines": {lines}}}"#
            )
        });
        let said: Vec<String> = said.collect();
        Ok(Reply {
            answer: format!(r#"{{"files": [{}]}}"#, said.join(",")),
            ..Reply::default()
        })
    }
}

impl Fake {
    /// Asked one after another they would never be so many, so it gives up
    /// after a while.
    fn wait_for_the_others(&self) {
        let now = self.asking.fetch_add(1, Ordering::SeqCst) + 1;
        self.most_asking.fetch_max(now, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(10);
        while self.most_asking.load(Ordering::SeqCst) < self.together && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.asking.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Here {
    dir: tempfile::TempDir,
}

impl Here {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn config(&self) -> PathBuf {
        let config = self.dir.path().join("config");
        fs::create_dir_all(&config).unwrap();
        config
    }

    fn judged(&self, judge: &Fake, files: &[PathBuf], budget: Budget) -> Vec<Finding> {
        let trusted = Trusted::load(&self.config());
        opinion(
            judge,
            files,
            &trusted,
            &self.config(),
            self.dir.path(),
            budget,
        )
    }
}

fn rules(found: &[Finding]) -> Vec<&'static str> {
    found.iter().map(|found| found.rule.id).collect()
}

#[test]
fn what_the_judge_finds_is_added_and_kept_for_the_bytes() {
    let here = Here::new();
    // In pieces: the first, alone in its question, fails; the rest is
    // asked with the other files.
    let failing = format!("FAIL\n{}", format!("{}\n", "x".repeat(99)).repeat(480));
    let files = [
        here.file("d.md", &failing),
        here.file("a.md", "fine"),
        here.file("b.md", "one\nEVIL"),
        here.file("c.md", "ODD"),
        here.dir.path().join("gone.md"),
    ];
    let judge = Fake::default();
    let found = here.judged(&judge, &files, Budget::ALL);
    let mut said = rules(&found);
    said.sort();
    assert_eq!(
        said,
        ["judge-malicious", "judge-suspicious", "judge-unavailable"]
    );
    let evil = found
        .iter()
        .find(|it| it.rule.id == "judge-malicious")
        .unwrap();
    assert_eq!((evil.file.as_path(), evil.line), (files[2].as_path(), 2));
    assert_eq!(evil.rule.severity, Severity::Danger);
    let odd = found
        .iter()
        .find(|it| it.rule.id == "judge-suspicious")
        .unwrap();
    assert_eq!(odd.line, 1, "no line named is the first");
    let failed = found
        .iter()
        .find(|it| it.rule.id == "judge-unavailable")
        .unwrap();
    assert_eq!(failed.file, files[0]);
    assert!(failed.excerpt.contains("timed out"), "{}", failed.excerpt);
    assert_eq!(judge.tested.load(Ordering::Relaxed), 1);

    // Again: what was judged is not asked again, what failed is.
    let again = Fake::default();
    let found = here.judged(&again, &files, Budget::ALL);
    assert_eq!(found.len(), 3);
    assert_eq!(
        again.asked.load(Ordering::Relaxed),
        2,
        "only the two pieces of the one that failed"
    );
    assert_eq!(
        again.tested.load(Ordering::Relaxed),
        0,
        "tested once per release"
    );
}

#[test]
fn nothing_is_asked_of_a_file_trusted_too_large_or_already_judged() {
    let here = Here::new();
    let trusted = here.file("t.md", "EVIL");
    let large = here.file("big.md", &"x".repeat(read::LARGEST as usize + 1));
    let sha = read::sha256(&fs::read(&trusted).unwrap());
    Trusted::trust(&here.config(), &trusted, &sha).unwrap();
    let judge = Fake::default();
    let found = here.judged(&judge, &[trusted, large.clone()], Budget::ALL);
    assert_eq!(rules(&found), ["judge-too-large"]);
    assert_eq!(found[0].file, large);
    assert_eq!(judge.asked.load(Ordering::Relaxed), 0);
    assert_eq!(
        judge.tested.load(Ordering::Relaxed),
        0,
        "no test with nothing to ask"
    );
}

#[test]
fn before_a_start_a_few_new_or_changed_files_are_judged_and_the_backlog_waits() {
    let here = Here::new();
    let odd = |n: usize| here.file(&format!("{n}.md"), &format!("ODD {n}"));
    let mut files: Vec<PathBuf> = (0..5).map(odd).collect();
    let judge = Fake::default();
    let first = here.judged(&judge, &files, Budget::LAUNCH);
    assert_eq!(
        rules(&first),
        ["judge-pending"],
        "the first start: all is the backlog"
    );
    assert!(first[0].excerpt.starts_with("5 files not judged yet"));
    assert_eq!(
        judge.asked.load(Ordering::Relaxed),
        0,
        "nothing asked, not even a test"
    );
    files[0] = here.file("0.md", "ODD again");
    files.extend((5..9).map(odd));
    let judge = Fake::default();
    let found = here.judged(&judge, &files, Budget::LAUNCH);
    let waiting = found
        .iter()
        .find(|it| it.rule.id == "judge-pending")
        .unwrap();
    assert_eq!(waiting.file, here.dir.path());
    assert!(
        waiting.excerpt.starts_with("6 files not judged yet"),
        "4 of the backlog and 2 of the 5 new or changed: {}",
        waiting.excerpt
    );
    let judged: Vec<&Path> = found
        .iter()
        .filter(|it| it.rule.id == "judge-suspicious")
        .map(|it| it.file.as_path())
        .collect();
    assert_eq!(
        judged,
        [&files[0], &files[5], &files[6]],
        "the changed, then the new"
    );
    let next = here.judged(&Fake::default(), &files, Budget::LAUNCH);
    assert_eq!(
        rules(&next)
            .iter()
            .filter(|id| **id == "judge-suspicious")
            .count(),
        5,
        "the next start judges both deferred files"
    );
    let found = here.judged(&Fake::default(), &files, Budget::ALL);
    assert_eq!(found.len(), 9);
    assert!(found.iter().all(|it| it.rule.id == "judge-suspicious"));
    let waiting = |config: &Path| -> BTreeMap<String, String> { store::load(config, "seen.json") };
    assert_eq!(
        waiting(&here.config()).len(),
        4,
        "only the original backlog"
    );
    here.judged(&Fake::default(), &files, Budget::LAUNCH);
    assert!(waiting(&here.config()).is_empty(), "judged, none waits");
}

#[test]
fn a_judge_that_fails_its_test_is_not_used_and_one_that_cannot_be_tested_is_tested_after_an_hour() {
    let here = Here::new();
    let files = [here.file("a.md", "EVIL")];
    let judge = Fake {
        broken_test: true,
        ..Fake::default()
    };
    let found = here.judged(&judge, &files, Budget::ALL);
    assert_eq!(rules(&found), ["judge-unavailable"]);
    assert!(found[0].excerpt.contains("not signed in"));
    assert_eq!(found[0].rule.severity, Severity::Caution);
    let found = here.judged(&judge, &files, Budget::ALL);
    assert_eq!(rules(&found), ["judge-unavailable"]);
    assert!(
        found[0].excerpt.contains("within the hour"),
        "{}",
        found[0].excerpt
    );
    assert_eq!(
        judge.tested.load(Ordering::Relaxed),
        1,
        "not tested again within the hour"
    );
    let past = std::time::SystemTime::now() - memo::FAILED_FOR;
    memo::failed(&here.config(), "fake:small", "not signed in", past).unwrap();
    let judge = Fake {
        unsafe_: true,
        ..Fake::default()
    };
    let found = here.judged(&judge, &files, Budget::ALL);
    assert_eq!(rules(&found), ["judge-unsafe"]);
    assert_eq!(judge.asked.load(Ordering::Relaxed), 0);
    let found = here.judged(&Fake::default(), &files, Budget::ALL);
    assert_eq!(
        rules(&found),
        ["judge-unsafe"],
        "refused until a new release"
    );
}

#[test]
fn what_is_left_when_the_time_is_up_waits() {
    let here = Here::new();
    memo::tested(&here.config(), "fake:small", "1.0", true).unwrap();
    let big = "ODD ".repeat(judge::CHUNK / 4 - 10);
    let files = [here.file("a.md", &big), here.file("b.md", &big)];
    let judge = Fake {
        slow: Some(LATER),
        ..Fake::default()
    };
    let budget = Budget {
        files: None,
        time: Some(TIME),
        at_once: 1,
        apart: false,
        new_only: false,
    };
    let found = here.judged(&judge, &files, budget);
    assert_eq!(rules(&found), ["judge-suspicious", "judge-pending"]);
    assert!(found[1].excerpt.starts_with("1 files"));
    let none = Budget {
        time: Some(Duration::ZERO),
        ..budget
    };
    let fresh = Here::new();
    let files = [fresh.file("a.md", "x")];
    let found = fresh.judged(&Fake::default(), &files, none);
    assert_eq!(rules(&found), ["judge-unavailable"], "no time to test it");
}

#[test]
fn verdicts_that_cannot_be_kept_are_told_of() {
    let here = Here::new();
    memo::tested(&here.config(), "fake:small", "1.0", true).unwrap();
    fs::create_dir_all(here.config().join("scan/verdicts.json")).unwrap();
    let found = here.judged(&Fake::default(), &[here.file("a.md", "EVIL")], Budget::ALL);
    assert_eq!(rules(&found), ["judge-malicious", "judge-unavailable"]);
    assert!(found[1].excerpt.contains("verdicts not kept"));
}

#[test]
fn a_question_takes_at_most_its_share_of_the_time() {
    assert_eq!(left(None), Some(CALL));
    assert_eq!(left(Some(Instant::now())), None);
    let far = Instant::now() + CALL * 2;
    assert_eq!(left(Some(far)), Some(CALL));
    let near = left(Some(Instant::now() + Duration::from_secs(5))).unwrap();
    assert!(near <= Duration::from_secs(5) && near > Duration::from_secs(4));
}

#[test]
fn before_a_start_each_file_is_its_own_question_asked_side_by_side() {
    let here = Here::new();
    let files: Vec<PathBuf> = (0..3)
        .map(|n| here.file(&format!("{n}.md"), &format!("note {n}")))
        .collect();
    let judge = Fake {
        together: 3,
        ..Fake::default()
    };
    let apart = Budget {
        new_only: false,
        ..Budget::LAUNCH
    };
    assert!(here.judged(&judge, &files, apart).is_empty());
    assert_eq!(judge.asked.load(Ordering::Relaxed), 3, "a question each");
    assert_eq!(judge.most_asking.load(Ordering::SeqCst), 3, "side by side");
    let fresh = Here::new();
    let files: Vec<PathBuf> = (0..3)
        .map(|n| fresh.file(&format!("{n}.md"), &format!("note {n}")))
        .collect();
    let judge = Fake::default();
    let packed = Budget {
        apart: false,
        ..apart
    };
    assert!(fresh.judged(&judge, &files, packed).is_empty());
    assert_eq!(judge.asked.load(Ordering::Relaxed), 1, "small files packed");
}

#[test]
fn many_questions_asked_at_once_each_get_their_answer() {
    let here = Here::new();
    let big = "x".repeat(judge::BATCH / 2 + 1);
    let mut files: Vec<PathBuf> = (0..6)
        .map(|n| here.file(&format!("{n}.md"), &format!("{big}{n}")))
        .collect();
    files.push(here.file("e.md", "EVIL"));
    let judge = Fake {
        together: 4,
        ..Fake::default()
    };
    let found = here.judged(&judge, &files, Budget::ALL);
    assert_eq!(rules(&found), ["judge-malicious"]);
    assert_eq!(judge.asked.load(Ordering::Relaxed), 6);
    assert_eq!(
        judge.most_asking.load(Ordering::SeqCst),
        4,
        "four at a time"
    );
}

#[test]
fn a_large_file_is_judged_in_pieces_the_gravest_standing_with_its_own_line() {
    let here = Here::new();
    let filler = format!("{}\n", "x".repeat(99)).repeat(300);
    let text = format!("{filler}ODD\n{filler}EVIL here\n{filler}");
    let file = here.file("big.md", &text);
    let judge = Fake::default();
    let found = here.judged(&judge, std::slice::from_ref(&file), Budget::ALL);
    assert_eq!(
        rules(&found),
        ["judge-malicious"],
        "the gravest piece stands"
    );
    assert_eq!(found[0].line, 602, "the line in the file, not in its piece");
    assert!(judge.asked.load(Ordering::Relaxed) >= 2, "asked in pieces");
    let again = here.judged(&Fake::default(), std::slice::from_ref(&file), Budget::ALL);
    assert_eq!(
        rules(&again),
        ["judge-malicious"],
        "kept for the whole file"
    );
    let other = here.file("other.md", &format!("{text}\n"));
    let one = Budget {
        files: Some(1),
        ..Budget::ALL
    };
    let found = here.judged(&Fake::default(), std::slice::from_ref(&other), one);
    assert_eq!(
        rules(&found),
        ["judge-malicious"],
        "a file counts once, not each piece"
    );
}

#[test]
fn a_large_file_not_judged_whole_in_time_waits() {
    let here = Here::new();
    memo::tested(&here.config(), "fake:small", "1.0", true).unwrap();
    let piece = format!("{}\n", "x".repeat(99)).repeat(400);
    let file = here.file("big.md", &format!("{piece}{piece}EVIL\n"));
    let judge = Fake {
        slow: Some(LATER),
        ..Fake::default()
    };
    let budget = Budget {
        files: None,
        time: Some(TIME),
        at_once: 1,
        apart: false,
        new_only: false,
    };
    let found = here.judged(&judge, std::slice::from_ref(&file), budget);
    assert_eq!(judge.asked.load(Ordering::Relaxed), 1, "one piece asked");
    assert_eq!(
        rules(&found),
        ["judge-pending"],
        "never safe for the pieces asked"
    );
    let later = here.judged(&Fake::default(), std::slice::from_ref(&file), Budget::ALL);
    assert_eq!(rules(&later), ["judge-malicious"], "nothing was kept of it");
}

#[test]
fn a_file_in_pieces_takes_its_gravest_and_is_never_safe_for_part_of_it() {
    let said = |kind: Kind, why: &str| -> Result<Verdict, String> {
        Ok(Verdict {
            verdict: kind,
            reason: why.into(),
            lines: vec![],
        })
    };
    let failed = || -> Result<Verdict, String> { Err("down".into()) };
    let reason = |found: Outcome| match found {
        Outcome::Judged(verdict) => format!("{:?} {}", verdict.verdict, verdict.reason),
        Outcome::Later => "later".into(),
        Outcome::Failed(why) => format!("failed {why}"),
    };
    let cases = [
        (
            vec![
                said(Kind::Safe, "a"),
                said(Kind::Suspicious, "b"),
                said(Kind::Suspicious, "c"),
            ],
            true,
            "Suspicious b",
        ),
        (
            vec![
                said(Kind::Safe, "a"),
                said(Kind::Malicious, "b"),
                said(Kind::Suspicious, "c"),
            ],
            true,
            "Malicious b",
        ),
        (
            vec![failed(), said(Kind::Malicious, "b")],
            true,
            "Malicious b",
        ),
        (vec![said(Kind::Malicious, "b")], false, "Malicious b"),
        (vec![said(Kind::Suspicious, "b")], false, "later"),
        (vec![], false, "later"),
        (vec![failed(), said(Kind::Suspicious, "b")], false, "later"),
        (
            vec![said(Kind::Suspicious, "b"), failed()],
            true,
            "failed down",
        ),
        (vec![said(Kind::Safe, "a")], true, "Safe a"),
        (vec![], true, "failed the judge gave no verdict"),
    ];
    for (said, whole, expected) in cases {
        assert_eq!(reason(outcome(said, whole)), expected);
    }
}

/// A Fake under another name.
struct Other(Fake);

impl Model for Other {
    fn id(&self) -> String {
        "other:small".into()
    }
    fn payer(&self) -> String {
        "other".into()
    }
    fn version(&self) -> String {
        self.0.version()
    }
    fn ask(&self, question: &Question, limit: Duration) -> Result<Reply> {
        self.0.ask(question, limit)
    }
}

#[test]
fn a_file_the_judge_would_load_as_its_own_goes_to_another_or_is_told_of() {
    let here = Here::new();
    fs::create_dir_all(here.dir.path().join("own")).unwrap();
    let mine = here.file("a.md", "EVIL");
    let theirs = here.file("own/b.md", "EVIL");
    let kept = here.file("own/c.md", "fine");
    let judge = Fake {
        own: vec![here.dir.path().join("own")],
        ..Fake::default()
    };
    let config = here.config();
    let sha256 = crate::core::scan::hashes::of_reader(&mut fs::File::open(&kept).unwrap()).unwrap();
    Trusted::trust(&config, &kept, &sha256).unwrap();
    let trusted = Trusted::load(&config);
    let place = here.dir.path();
    let files = [mine.clone(), theirs.clone(), kept];
    let asked = AtomicUsize::new(0);
    let other = || {
        asked.fetch_add(1, Ordering::Relaxed);
        Some(Box::new(Other(Fake::default())) as Box<dyn Model>)
    };
    let found = routed(
        &judge,
        &other,
        &files,
        &trusted,
        &config,
        place,
        Budget::ALL,
    );
    let said: Vec<_> = found
        .iter()
        .map(|it| (it.file.clone(), it.rule.id))
        .collect();
    assert_eq!(
        said,
        [
            (mine.clone(), "judge-malicious"),
            (theirs.clone(), "judge-malicious")
        ]
    );
    assert_eq!(
        judge.asked.load(Ordering::Relaxed),
        1,
        "its own never given to it"
    );
    assert_eq!(asked.load(Ordering::Relaxed), 1);
    let none = || None;
    let alone = Fake {
        own: vec![here.dir.path().join("own")],
        ..Fake::default()
    };
    let found = routed(&alone, &none, &files, &trusted, &config, place, Budget::ALL);
    let said: Vec<_> = found
        .iter()
        .map(|it| (it.file.clone(), it.rule.id))
        .collect();
    assert_eq!(
        said,
        [(mine.clone(), "judge-malicious"), (theirs, "judge-self")]
    );
    assert!(
        found[1].sha256.is_some(),
        "trusted as it is from the warning"
    );
    let never = || -> Option<Box<dyn Model>> { panic!("asked for with nothing of its own") };
    let found = routed(
        &Fake::default(),
        &never,
        &[mine],
        &trusted,
        &config,
        place,
        Budget::ALL,
    );
    assert_eq!(rules(&found), ["judge-malicious"]);
}

#[test]
fn a_judge_that_does_not_answer_in_time_is_not_asked_for_an_hour() {
    let here = Here::new();
    let files = [here.file("a.md", "LATE")];
    let judge = Fake::default();
    let found = here.judged(&judge, &files, Budget::ALL);
    assert_eq!(rules(&found), ["judge-unavailable"]);
    let found = here.judged(&judge, &files, Budget::ALL);
    assert!(
        found[0].excerpt.contains("did not answer in time"),
        "{}",
        found[0].excerpt
    );
    assert_eq!(judge.asked.load(Ordering::Relaxed), 1);
    let other = Here::new();
    let files_there = [other.file("b.md", "FAIL")];
    let failing = Fake::default();
    other.judged(&failing, &files_there, Budget::ALL);
    other.judged(&failing, &files_there, Budget::ALL);
    assert_eq!(
        failing.asked.load(Ordering::Relaxed),
        2,
        "a failure in time is asked again"
    );
}

#[test]
fn what_judges_said_before_is_kept_and_the_files_none_saw_are_counted() {
    let here = Here::new();
    let judged = here.file("a.md", "EVIL");
    let safe = here.file("b.md", "fine");
    let unseen = here.file("c.md", "new");
    let trusted_file = here.file("d.md", "mine");
    let big = here.file("e.md", &"x".repeat(read::LARGEST as usize + 1));
    let config = here.config();
    here.judged(
        &Fake::default(),
        &[judged.clone(), safe.clone()],
        Budget::ALL,
    );
    let sha256 =
        crate::core::scan::hashes::of_reader(&mut fs::File::open(&trusted_file).unwrap()).unwrap();
    Trusted::trust(&config, &trusted_file, &sha256).unwrap();
    let trusted = Trusted::load(&config);
    let gone = here.dir.path().join("gone.md");
    let files = [judged.clone(), safe, unseen, trusted_file, big, gone];
    let kept = kept(&files, &trusted, &config);
    assert_eq!(kept.unjudged, 2, "the new one and the one too large");
    let said: Vec<_> = kept
        .found
        .iter()
        .map(|it| (it.file.clone(), it.rule.id))
        .collect();
    assert_eq!(said, [(judged, "judge-malicious")]);
    let none = kept_of_none(&here);
    assert_eq!(none.unjudged, 0);
}

fn kept_of_none(here: &Here) -> Kept {
    kept(&[], &Trusted::default(), &here.config())
}

#[test]
fn only_what_says_a_judge_did_not_see_a_file_is_counted_as_unseen() {
    for unseen in [
        &JUDGE_UNAVAILABLE,
        &JUDGE_TOO_LARGE,
        &JUDGE_UNSAFE,
        &JUDGE_PENDING,
        &JUDGE_SELF,
    ] {
        assert!(is_unseen(unseen), "{}", unseen.id);
    }
    for seen in [&JUDGE_MALICIOUS, &JUDGE_SUSPICIOUS] {
        assert!(!is_unseen(seen), "{}", seen.id);
    }
}

#[test]
fn deadline_never_suppresses_the_watch() {
    for (late_test, time, text) in [
        (false, 30, "LATE"),
        (true, 30, "normal"),
        (false, 0, "normal"),
    ] {
        let here = Here::new();
        let files = [here.file("a.md", text)];
        let judge = Fake {
            late_test,
            ..Fake::default()
        };
        let budget = Budget {
            time: Some(Duration::from_secs(time)),
            ..Budget::ALL
        };
        let found = here.judged(&judge, &files, budget);
        assert_eq!(rules(&found), ["judge-unavailable"]);
        let watch = Fake::default();
        here.judged(&watch, &files, Budget::ALL);
        assert_eq!(
            watch.asked.load(Ordering::Relaxed),
            1,
            "{late_test} {time} {text}"
        );
    }
}

#[test]
fn launch_prioritizes_execution_before_prose() {
    for (name, text) in [
        ("settings.json", r#"{"command":"ODD"}"#),
        ("hook.sh", "ODD"),
        ("SKILL.md", "---\nhooks:\n  command: ODD\n---"),
        (".mcp.json", r#"{"mcpServers":{"x":{"command":"ODD"}}}"#),
    ] {
        let here = Here::new();
        let judge = Fake::default();
        here.judged(&judge, &[], Budget::LAUNCH);
        let risk = here.file(name, text);
        let files = [
            here.file("1.md", "one"),
            here.file("2.md", "two"),
            here.file("3.md", "three"),
            risk.clone(),
        ];
        let found = here.judged(&judge, &files, Budget::LAUNCH);
        assert!(
            found
                .iter()
                .any(|f| f.file == risk && f.rule.id == "judge-suspicious"),
            "{name}: {found:?}"
        );
        assert_eq!(
            kept(&files, &Trusted::default(), &here.config()).unjudged,
            1
        );
    }
}

/// Each file's hash kept in `config` made `bogus`, its stamp kept: what
/// the system says of the file no longer tells the bytes.
fn hashes_kept_as(config: &Path, bogus: &str) {
    let mut kept: BTreeMap<String, serde_json::Value> = store::load(config, "hashes.json");
    assert!(!kept.is_empty(), "hashed and kept");
    for kept in kept.values_mut() {
        kept["sha256"] = bogus.into();
    }
    store::save(config, "hashes.json", &kept).unwrap();
}

/// Each of `files` hashed and kept, none judged.
fn hashed_only(here: &Here, files: &[PathBuf]) {
    let none = Budget {
        files: Some(0),
        time: None,
        at_once: 1,
        apart: false,
        new_only: false,
    };
    let found = here.judged(&Fake::default(), files, none);
    assert_eq!(rules(&found), ["judge-pending"]);
}

#[test]
fn a_file_is_judged_under_the_sha256_of_the_very_text_the_judge_read() {
    let here = Here::new();
    let file = here.file("a.md", "ODD");
    let real = read::sha256(b"ODD");
    let bogus = "f".repeat(64);
    hashed_only(&here, std::slice::from_ref(&file));
    hashes_kept_as(&here.config(), &bogus);
    let judge = Fake::default();
    let found = here.judged(&judge, std::slice::from_ref(&file), Budget::ALL);
    assert_eq!(rules(&found), ["judge-suspicious"]);
    assert_eq!(found[0].sha256.as_deref(), Some(real.as_str()));
    let verdicts = Verdicts::load(&here.config());
    assert!(
        verdicts.of(&real, &judge.id()).is_some(),
        "kept for the bytes read"
    );
    assert!(verdicts.of(&bogus, &judge.id()).is_none());
}

#[test]
fn a_file_read_to_be_judged_is_placed_again_by_the_bytes_read() {
    let here = Here::new();
    let trusted = here.file("t.md", "EVIL");
    let judged = here.file("j.md", "ODD");
    let files = [trusted.clone(), judged.clone()];
    hashed_only(&here, &files);
    let real = read::sha256(b"EVIL");
    Trusted::trust(&here.config(), &trusted, &real).unwrap();
    let mut verdicts = Verdicts::load(&here.config());
    let said = Verdict {
        verdict: Kind::Malicious,
        reason: "said before".into(),
        lines: vec![],
    };
    verdicts.keep(&read::sha256(b"ODD"), "fake:small", said);
    verdicts.save(&here.config()).unwrap();
    hashes_kept_as(&here.config(), &"f".repeat(64));
    let judge = Fake::default();
    let found = here.judged(&judge, &files, Budget::ALL);
    let said: Vec<_> = found.iter().map(|it| (&it.file, it.rule.id)).collect();
    assert_eq!(said, [(&judged, "judge-malicious")], "trusted left out");
    assert_eq!(judge.asked.load(Ordering::Relaxed), 0, "nothing asked");
}

fn unread(name: &str) -> Unread {
    Unread {
        file: PathBuf::from(name),
        sha256: String::new(),
    }
}

#[test]
fn once_enough_files_that_run_are_read_nothing_more_is() {
    let names = ["x.sh", "settings.json", "a.md", "b.md"];
    let mut read: Vec<PathBuf> = Vec::new();
    let mut load = |file: &Unread| {
        read.push(file.file.clone());
        Some(Sample {
            first: 1,
            file: file.file.clone(),
            text: "prose".into(),
            sha256: String::new(),
        })
    };
    let chose = chosen(names.map(unread).into(), 2, &mut load);
    let chose: Vec<_> = chose.iter().map(|it| it.file.clone()).collect();
    assert_eq!(chose, [PathBuf::from("x.sh"), "settings.json".into()]);
    assert_eq!(read, chose, "the files after them never read");
}

#[test]
fn the_files_chosen_are_those_sorting_all_of_them_read_would_choose() {
    let files = [
        ("a.md", "prose"),
        ("b.md", "#!/bin/sh\nrun"),
        ("c.sh", "prose"),
        ("d.md", "---\nhooks:\n  x: y\n---\n"),
        ("e.md", "more prose"),
        ("gone.md", ""),
        ("f.md", "---\nname: x\n---\n"),
    ];
    let sample = |name: &str, text: &str| Sample {
        first: 1,
        file: PathBuf::from(name),
        text: text.into(),
        sha256: String::new(),
    };
    for most in 0..=files.len() {
        let mut all: Vec<Sample> = files
            .iter()
            .filter(|(name, _)| *name != "gone.md")
            .map(|(name, text)| sample(name, text))
            .collect();
        all.sort_by_key(|it| !runs(it));
        all.truncate(most);
        let mut load = |file: &Unread| {
            let (name, text) = files
                .iter()
                .find(|(name, _)| file.file == Path::new(name))?;
            (*name != "gone.md").then(|| sample(name, text))
        };
        let chose = chosen(files.map(|(name, _)| unread(name)).into(), most, &mut load);
        let names = |it: &[Sample]| it.iter().map(|it| it.file.clone()).collect::<Vec<_>>();
        assert_eq!(names(&chose), names(&all), "{most}");
    }
}

#[test]
fn at_the_ceiling_files_wait_and_none_is_kept_as_judged() {
    let here = Here::new();
    let config = here.config();
    let file = here.file("a.md", "EVIL");
    let judge = Fake::default();
    // A start before this file was there: it is new, no backlog.
    here.judged(&judge, &[], Budget::LAUNCH);
    ceiling::spend_all(&config, "fake", SystemTime::now());

    // Not even its test is asked, and that is no failure of the judge.
    let found = here.judged(&judge, std::slice::from_ref(&file), Budget::ALL);
    assert_eq!(rules(&found), ["judge-pending"]);
    assert!(
        found[0]
            .excerpt
            .starts_with("1 files not judged yet: a judge is asked at most")
    );
    assert_eq!(judge.tested.load(Ordering::Relaxed), 0);
    assert!(memo::failed_lately(&config, "fake:small", SystemTime::now()).is_none());

    // Tested before: the file itself is what waits.
    memo::tested(&config, "fake:small", "1.0", true).unwrap();
    for budget in [Budget::ALL, Budget::LAUNCH] {
        let found = here.judged(&judge, std::slice::from_ref(&file), budget);
        assert_eq!(rules(&found), ["judge-pending"]);
        assert!(found[0].excerpt.contains("asked at most"), "{budget:?}");
    }
    assert_eq!(judge.asked.load(Ordering::Relaxed), 0);
    let kept: BTreeMap<String, Verdict> = store::load(&config, "verdicts.json");
    assert!(kept.is_empty(), "never kept as clean");

    // Once questions are a day old it is judged, at a start too.
    ceiling::spend_all(&config, "fake", SystemTime::now() - ceiling::WINDOW);
    let found = here.judged(&judge, std::slice::from_ref(&file), Budget::LAUNCH);
    assert_eq!(rules(&found), ["judge-malicious"]);
}

#[test]
fn a_stand_in_on_another_account_is_asked_when_the_judge_is_at_its_ceiling() {
    let here = Here::new();
    fs::create_dir_all(here.dir.path().join("own")).unwrap();
    let mine = here.file("a.md", "EVIL");
    let theirs = here.file("own/b.md", "EVIL");
    let judge = Fake {
        own: vec![here.dir.path().join("own")],
        ..Fake::default()
    };
    ceiling::spend_all(&here.config(), "fake", SystemTime::now());
    let stand_in = || Some(Box::new(Other(Fake::default())) as Box<dyn Model>);
    let found = routed(
        &judge,
        &stand_in,
        &[mine, theirs.clone()],
        &Trusted::default(),
        &here.config(),
        here.dir.path(),
        Budget::ALL,
    );
    assert_eq!(rules(&found), ["judge-pending", "judge-malicious"]);
    assert_eq!(found[1].file, theirs);
}

#[test]
fn what_a_question_carries_is_counted_before_it_is_asked() {
    let here = Here::new();
    let config = here.config();
    let file = here.file("a.md", &"fine\n".repeat(1000));
    here.judged(&Fake::default(), &[file], Budget::ALL);
    let kept: serde_json::Value = store::load(&config, "judge-spent.json");
    let bytes = |at: usize| kept[at]["bytes"].as_u64().unwrap();
    // Its test, then the file.
    assert!(bytes(0) > judge::PROMPT.len() as u64, "{kept}");
    assert!(bytes(1) > bytes(0) + 4000, "{kept}");
    assert_eq!(kept[1]["payer"], "fake");
    assert_eq!(kept.as_array().unwrap().len(), 2);
}
