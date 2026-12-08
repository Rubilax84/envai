//! `envai recall --tune`: fine-tunes the rerank model on the user's own
//! sessions, on their Mac, and switches recall to it only if it finds
//! measurably more. Each step is its own module: what the person is told and
//! whether it may start (`consent`), the pairs (`turns`, `mine`, `pairs`), the Python
//! environment, the one Python it fits and how Python runs (`venv`,
//! `platform`, `python`), one run at a time
//! (`lock`), the comparison
//! (`check`) and the kept model (`package`, `active_model`).
//!
//! Nothing leaves the computer: the pairs and the trained PyTorch weights
//! live in scratch folders deleted when the run ends, success, failure or
//! Ctrl-C while Python runs (`interrupt`); a run killed outright leaves them
//! to the next `--tune` or `--untune`, which deletes them first
//! (`clear_left_over`).

pub mod check;
pub mod consent;
pub mod interrupt;
pub mod lock;
pub mod mine;
pub mod package;
pub mod pairs;
pub mod platform;
pub mod python;
pub mod scratch;
pub mod turns;
pub mod venv;

use std::path::{Path, PathBuf};

use anyhow::Result;

use super::TranscriptRef;
use super::active_model;
use check::Verdict;
use mine::Mined;

pub const TUNE_DIR: &str = "tune";
const PAIRS: &str = "pairs";
const OUT: &str = "out";
/// Where tune.py leaves the converted package inside its out folder.
#[cfg(target_os = "macos")]
const PACKAGE: &str = "package";

pub struct Job<'a> {
    pub tune_dir: PathBuf,
    pub models_dir: PathBuf,
    /// The user the tune folder and the venv must belong to.
    pub user: u32,
    /// The system's Python 3.13, which makes the venv.
    pub python: PathBuf,
    pub transcripts: &'a [TranscriptRef],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub mined: Mined,
    pub minutes: f64,
    /// recall@5 on the held-out pairs of the model used until now, and of the new one.
    pub old: f64,
    pub new: f64,
    /// The new model's id when recall switched to it.
    pub swapped: Option<String>,
}

#[cfg(target_os = "macos")]
pub fn run(job: &Job, say: &dyn Fn(&str)) -> Result<Report> {
    use anyhow::Context;
    use pairs::{PairsDir, Split};
    use python::Python;
    use scratch::Scratch;
    use std::time::Instant;
    use venv::TuneDir;

    let current = active_model::active(&job.models_dir)
        .context("there is no model to improve yet: run envai recall --get-model first")?;
    let dir = TuneDir::open(&job.tune_dir, job.user)?;
    let scripts = dir.write_scripts()?;
    say("Preparing the Python environment (the first run downloads and installs about 1.2 GB)");
    let python = dir.venv(&job.python, &scripts)?;
    say("Reading this account's sessions");
    let pairs = PairsDir::create(&dir.join(PAIRS))?;
    let mined = mine::mine(job.transcripts, &pairs)?;
    say(&format!(
        "{} pairs to train on and {} to check with, from {} transcripts",
        mined.train, mined.held_out, mined.transcripts
    ));
    mined.enough()?;
    let out = Scratch::create(&dir.join(OUT))?;
    let started = Instant::now();
    Python::new(&python, &dir)
        .arg(scripts.join("tune.py"))
        .arg(pairs.path(Split::Train))
        .arg(out.path())
        .run("fine-tune the model")?;
    let minutes = started.elapsed().as_secs_f64() / 60.0;
    say("Comparing the new model with the one recall uses now, through Core ML");
    let held_out = pairs.read(Split::HeldOut)?;
    let package = out.path().join(PACKAGE);
    let old = check::recall_at(&load(&current.dir)?, &held_out)?;
    let new = check::recall_at(&load(&package)?, &held_out)?;
    let swapped = settle(check::verdict(old, new), &package, &job.models_dir)?;
    Ok(Report {
        mined,
        minutes,
        old,
        new,
        swapped,
    })
}

#[cfg(target_os = "macos")]
fn load(dir: &Path) -> Result<envai_embed::Model> {
    use anyhow::Context;
    envai_embed::Model::at(dir).with_context(|| format!("no Core ML model in {}", dir.display()))
}

/// Deletes the scratch folders a run killed outright left in `tune_dir`;
/// not while a run holds the lock, since they are that run's.
pub fn clear_left_over(tune_dir: &Path) -> Result<()> {
    let is_dir = std::fs::symlink_metadata(tune_dir).is_ok_and(|found| found.is_dir());
    if !is_dir {
        return Ok(());
    }
    let Some(_lock) = lock::RunLock::try_take(tune_dir)? else {
        return Ok(());
    };
    for name in [venv::TMP, PAIRS, OUT] {
        scratch::remove(&tune_dir.join(name))?;
    }
    Ok(())
}

/// A swap moves the package into the models folder and makes it recall's
/// model; a keep leaves it where it is, to be deleted with the run.
pub fn settle(verdict: Verdict, package: &Path, models_dir: &Path) -> Result<Option<String>> {
    match verdict {
        Verdict::Keep => Ok(None),
        Verdict::Swap => {
            let id = package::install(package, models_dir)?;
            active_model::switch_to(models_dir, &id)?;
            Ok(Some(id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::recall::model::MODEL_ID;
    use std::fs;

    fn fake_model(dir: &Path) {
        fs::create_dir_all(dir.join("model.mlpackage")).unwrap();
        fs::write(dir.join("model.mlpackage/weight.bin"), "w").unwrap();
        fs::write(dir.join("tokenizer.json"), "{}").unwrap();
    }

    #[test]
    fn a_swap_installs_the_new_model_and_makes_it_recalls() {
        let root = tempfile::tempdir().unwrap();
        let (models, package) = (root.path().join("models"), root.path().join("out/package"));
        fake_model(&models.join(MODEL_ID));
        fake_model(&package);
        let id = settle(Verdict::Swap, &package, &models).unwrap().unwrap();
        assert_eq!(active_model::active(&models).unwrap().id, id);
        assert_eq!(active_model::revert(&models).unwrap(), MODEL_ID);
    }

    #[test]
    fn left_over_scratch_is_deleted_unless_a_run_holds_the_lock() {
        let root = tempfile::tempdir().unwrap();
        let tune = root.path().join(TUNE_DIR);
        clear_left_over(&tune).unwrap();
        assert!(!tune.exists(), "no tune folder is made");
        let left = [venv::TMP, PAIRS, OUT].map(|name| tune.join(name));
        for dir in &left {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("train.jsonl"), "masked pairs").unwrap();
        }
        fs::create_dir_all(tune.join("venv")).unwrap();
        let held = lock::RunLock::take(&tune).unwrap();
        clear_left_over(&tune).unwrap();
        assert!(
            left.iter().all(|dir| dir.exists()),
            "a running run's folders stay"
        );
        drop(held);
        lock::retake(|| clear_left_over(&tune));
        assert!(left.iter().all(|dir| !dir.exists()));
        assert!(tune.join("venv").exists(), "the venv is kept");
    }

    #[test]
    fn a_keep_changes_nothing_recall_loads() {
        let root = tempfile::tempdir().unwrap();
        let (models, package) = (root.path().join("models"), root.path().join("out/package"));
        fake_model(&models.join(MODEL_ID));
        fake_model(&package);
        assert_eq!(settle(Verdict::Keep, &package, &models).unwrap(), None);
        assert_eq!(active_model::active(&models).unwrap().id, MODEL_ID);
        assert_eq!(
            fs::read_dir(&models).unwrap().count(),
            1,
            "nothing was added"
        );
    }
}
