//! The judge is on by default, so a person is told once, the first time it
//! asks anything at a terminal, who read their files and how to turn it
//! off. That they were told is kept beside `judges.json`.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::Result;

use super::judge::{Model, Question, Reply};
use super::store;

const TOLD: &str = "judge-told.json";

/// A judge, noting whether it was asked anything.
pub struct Noting<'a> {
    judge: &'a dyn Model,
    asked: AtomicBool,
}

impl<'a> Noting<'a> {
    pub fn new(judge: &'a dyn Model) -> Self {
        Self {
            judge,
            asked: AtomicBool::new(false),
        }
    }

    pub fn was_asked(&self) -> bool {
        self.asked.load(Ordering::Relaxed)
    }
}

impl Model for Noting<'_> {
    fn id(&self) -> String {
        self.judge.id()
    }

    fn payer(&self) -> String {
        self.judge.payer()
    }

    fn version(&self) -> String {
        self.judge.version()
    }

    fn ask(&self, question: &Question, limit: Duration) -> Result<Reply> {
        self.asked.store(true, Ordering::Relaxed);
        self.judge.ask(question, limit)
    }

    fn own(&self) -> Vec<std::path::PathBuf> {
        self.judge.own()
    }
}

/// Whether the person was told.
pub fn is_told(config_dir: &Path) -> bool {
    store::load::<bool>(config_dir, TOLD)
}

/// That the person was told.
pub fn told(config_dir: &Path) -> Result<()> {
    store::save(config_dir, TOLD, &true)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Answers;

    impl Model for Answers {
        fn id(&self) -> String {
            "codex:small".into()
        }
        fn payer(&self) -> String {
            "codex".into()
        }
        fn version(&self) -> String {
            "1".into()
        }
        fn ask(&self, _: &Question, _: Duration) -> Result<Reply> {
            Ok(Reply::default())
        }
        fn own(&self) -> Vec<std::path::PathBuf> {
            vec!["/h/.gemini".into()]
        }
    }

    #[test]
    fn a_judge_is_noted_once_asked_and_a_person_told_once() {
        let noting = Noting::new(&Answers);
        assert_eq!(
            (noting.id(), noting.version()),
            ("codex:small".into(), "1".into())
        );
        assert_eq!(noting.payer(), "codex");
        assert_eq!(noting.own(), [std::path::PathBuf::from("/h/.gemini")]);
        assert!(!noting.was_asked());
        noting
            .ask(
                &super::super::judge::question(&[], "n"),
                Duration::from_secs(1),
            )
            .unwrap();
        assert!(noting.was_asked());
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_told(dir.path()));
        told(dir.path()).unwrap();
        assert!(is_told(dir.path()));
    }
}
