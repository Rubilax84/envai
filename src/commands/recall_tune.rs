//! `envai recall --tune` and `--untune`: the checks and the question before
//! the run, then the run and its numbers. The work is
//! `core::recall::tune`'s; this file only talks to the person.

use anyhow::Result;

use super::app::App;
use crate::core::recall::{active_model, model, stale, tune};

/// Every `--tune`, even one refused, first deletes what a killed run left.
pub fn tune(app: &App, yes: bool) -> Result<()> {
    clear_left_over(app)?;
    run(app, yes)
}

pub fn untune(app: &App) -> Result<()> {
    clear_left_over(app)?;
    let id = active_model::revert(&app.paths.models_dir())?;
    println!("Recall now uses {id}.");
    Ok(())
}

/// The scratch folders of a run killed outright, and the vectors of tuned
/// models no longer kept.
fn clear_left_over(app: &App) -> Result<()> {
    tune::clear_left_over(&app.paths.cache_dir.join(tune::TUNE_DIR))?;
    stale::forget_pruned_models(&app.paths, &app.paths.models_dir())
}

#[cfg(target_os = "macos")]
fn run(app: &App, yes: bool) -> Result<()> {
    use anyhow::{Context, bail};
    use std::io::IsTerminal;
    use std::os::unix::fs::MetadataExt;
    use tune::consent;

    let models_dir = app.paths.models_dir();
    if !model::is_installed(&models_dir) {
        bail!("--tune improves the model recall downloads: run envai recall --get-model first");
    }
    consent::refuse_unless_plugged_in(consent::pmset)?;
    let python = crate::core::programs::find(tune::venv::PYTHON, std::env::var_os("PATH"), &[])
        .with_context(|| {
            format!(
                "--tune needs {} on the PATH (brew install python@3.13)",
                tune::venv::PYTHON
            )
        })?;
    tune::platform::check(&python)?;
    let tune_dir = app.paths.cache_dir.join(tune::TUNE_DIR);
    println!("{}\n", consent::plan(&tune_dir, &models_dir));
    let ask = || super::ask::confirmed("envai recall --tune", "Start?");
    if !consent::agreed(yes, std::io::stdin().is_terminal(), ask)? {
        println!("Nothing was done.");
        return Ok(());
    }
    let registry = app.store.load()?;
    let claude_config_dir = app.named_by_terminal();
    let transcripts = super::recall::in_scope(app, &registry, claude_config_dir.as_deref(), true);
    let job = tune::Job {
        tune_dir,
        models_dir,
        user: std::fs::metadata(&app.paths.home)?.uid(),
        python,
        transcripts: &transcripts,
    };
    let report = tune::run(&job, &|line| println!("{line}"))?;
    stale::forget_pruned_models(&app.paths, &app.paths.models_dir())?;
    println!("{}", summary(&report));
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn run(_app: &App, _yes: bool) -> Result<()> {
    Err(model::unsupported_platform())
}

#[cfg(target_os = "macos")]
fn summary(report: &tune::Report) -> String {
    let numbers = format!(
        "Trained {:.0} minutes on {} pairs; recall@5 on {} held-out questions: {:.3} before, {:.3} now.",
        report.minutes, report.mined.train, report.mined.held_out, report.old, report.new
    );
    match &report.swapped {
        Some(id) => {
            format!("{numbers}\nRecall now uses {id}; envai recall --untune switches back.")
        }
        None => format!(
            "{numbers}\nNot better by {:.2}, so recall keeps the model it had.",
            tune::check::MIN_GAIN
        ),
    }
}
