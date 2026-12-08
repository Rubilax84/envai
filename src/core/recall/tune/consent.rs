//! What `--tune` tells the person before it starts, and whether it may: a
//! long GPU job that downloads a gigabyte and reads every session is never
//! started by surprise, nor on battery.

use std::path::Path;

use anyhow::{Result, bail};

/// Printed before the question, and with `--yes` instead of it.
pub fn plan(tune_dir: &Path, models_dir: &Path) -> String {
    format!(
        "envai recall --tune fine-tunes the model recall reorders hits with on your own sessions, on this Mac.

  1. A Python 3.13 environment in {tune}/venv, with the packages scripts/recall-model/requirements.txt
     pins by version and sha256 (about 0.7 GB, installed once), and the base model's weights at
     their pinned revision and sha256 (about 0.5 GB, downloaded once).
  2. Your questions and the answers they got, from this account's Claude and Codex sessions,
     masked like everything recall keeps, written to {tune}/pairs (readable by you only).
  3. About 10-30 minutes on the GPU, in the background, plugged in: on battery it does not start.
  4. The new model is checked against the one recall uses now on sessions it never trained on;
     it replaces it only if it finds clearly more ({models}). `envai recall --untune` switches back.

The pairs and the trained weights never leave this computer and are deleted when it ends, also when
you stop it with Ctrl-C; whatever a run killed outright leaves, the next --tune or --untune deletes.",
        tune = tune_dir.display(),
        models = models_dir.display(),
    )
}

/// `--yes` agrees without a question; at a terminal the person is asked, no
/// by default; elsewhere nobody can answer, so nothing starts. Whether to go on.
pub fn agreed(yes: bool, terminal: bool, ask: impl FnOnce() -> Result<bool>) -> Result<bool> {
    if yes {
        return Ok(true);
    }
    if !terminal {
        bail!("--tune asks before it starts; pass --yes to agree without the question");
    }
    ask()
}

/// `pmset -g batt` names the source the Mac draws from; anything but the
/// mains (a battery, a UPS, an answer it cannot read) does not start a run.
pub fn refuse_unless_plugged_in(pmset: impl FnOnce() -> Result<String>) -> Result<()> {
    let output = pmset()?;
    if !output.contains("'AC Power'") {
        bail!("this Mac runs on battery; --tune is a long GPU job, plug it in and run it again");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn pmset() -> Result<String> {
    use anyhow::Context;
    let output = std::process::Command::new("/usr/bin/pmset")
        .args(["-g", "batt"])
        .output()
        .context("cannot ask pmset where the power comes from")?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn never_asked() -> Result<bool> {
        panic!("asked although the answer was given")
    }

    #[test]
    fn yes_agrees_without_asking_even_without_a_terminal() {
        assert!(agreed(true, false, never_asked).unwrap());
        assert!(agreed(true, true, never_asked).unwrap());
    }

    #[test]
    fn at_a_terminal_the_answer_decides() {
        assert!(agreed(false, true, || Ok(true)).unwrap());
        assert!(!agreed(false, true, || Ok(false)).unwrap());
        assert!(agreed(false, true, || bail!("cancelled")).is_err());
    }

    #[test]
    fn without_a_terminal_or_yes_nothing_starts() {
        let err = agreed(false, false, never_asked).unwrap_err().to_string();
        assert!(err.contains("--yes"), "{err}");
    }

    #[test]
    fn only_mains_power_lets_it_start() {
        let ac = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t80%; AC attached; not charging present: true";
        assert!(refuse_unless_plugged_in(|| Ok(ac.into())).is_ok());
        let desktop = "Now drawing from 'AC Power'\n";
        assert!(refuse_unless_plugged_in(|| Ok(desktop.into())).is_ok());
        let battery = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t64%; discharging; 3:10 remaining present: true";
        let err = refuse_unless_plugged_in(|| Ok(battery.into()))
            .unwrap_err()
            .to_string();
        assert!(err.contains("battery"), "{err}");
        assert!(refuse_unless_plugged_in(|| Ok("Now drawing from 'UPS Power'".into())).is_err());
        assert!(refuse_unless_plugged_in(|| Ok(String::new())).is_err());
        assert!(refuse_unless_plugged_in(|| bail!("no pmset")).is_err());
    }

    #[test]
    fn the_plan_names_the_places_the_downloads_and_that_nothing_leaves() {
        let text = plan(Path::new("/c/tune"), Path::new("/c/models"));
        for part in [
            "/c/tune/venv",
            "/c/tune/pairs",
            "sha256",
            "masked",
            "battery",
            "--untune",
            "never leave",
            "Ctrl-C",
            "the next --tune or --untune deletes",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
    }
}
