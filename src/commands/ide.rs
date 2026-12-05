use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::app::App;
use crate::core::ide::{self, Ide, State, wrapper_file, write_wrapper};
use crate::ui::report;

const NONE: &str = "No IDE with Claude in it was found: VS Code, VSCodium, Cursor, Windsurf, or one of JetBrains with the Claude Code plugin";

pub fn run(app: &App, undo: bool) -> Result<()> {
    let told = match undo {
        true => take_back(app)?,
        false => set_up(app)?,
    };
    if told.is_empty() {
        println!("{NONE}");
    }
    for (name, said) in &told {
        println!("{}", report::ide(name, said));
    }
    Ok(())
}

pub fn found(app: &App) -> Vec<Ide> {
    let settings = &app.paths.places.settings;
    ide::found(app.home(), settings, &wrapper_file(&app.paths.config_dir))
}

/// Those that start a Claude of their own until they are set up.
pub fn lacking(app: &App) -> Vec<String> {
    let lacking = found(app).into_iter().filter(Ide::can_be_set_up);
    lacking.map(|ide| ide.name).collect()
}

/// Each one's name and what is now true of it.
pub fn set_up(app: &App) -> Result<Vec<(String, String)>> {
    let wrapper = wrapper_file(&app.paths.config_dir);
    let found = found(app);
    if found
        .iter()
        .any(|ide| ide.can_be_set_up() || ide.is_set_up())
    {
        write_wrapper(&wrapper, &itself()?)?;
    }
    let told = found.into_iter().map(|ide| {
        let said = match ide.can_be_set_up().then(|| ide.set_up(&wrapper)) {
            Some(Ok(())) => report::ide_set_up().into(),
            Some(Err(error)) => format!("was not set up: {error:#}"),
            None => report::ide_state(&ide),
        };
        (ide.name, said)
    });
    Ok(told.collect())
}

fn take_back(app: &App) -> Result<Vec<(String, String)>> {
    let told = found(app).into_iter().map(|ide| {
        let said = match ide.is_set_up().then(|| ide.take_back()) {
            Some(Ok(())) => "starts its own Claude again".into(),
            Some(Err(error)) => format!("was left as it is: {error:#}"),
            None if ide.state == State::Unset => "was not set up".into(),
            None => report::ide_state(&ide),
        };
        (ide.name, said)
    });
    Ok(told.collect())
}

/// For the dashboard: one line of it.
pub fn set_up_those(app: &App) -> Result<String> {
    let lacking = lacking(app);
    let told = set_up(app)?;
    let failed = told
        .iter()
        .find(|(name, said)| lacking.contains(name) && said != report::ide_set_up());
    match failed {
        Some((name, said)) => bail!("{name} {said}"),
        None => Ok(format!("{} set up. Reload the window", lacking.join(", "))),
    }
}

/// As it was called: the link Homebrew keeps leads on to the next version.
fn itself() -> Result<PathBuf> {
    let program = std::env::current_exe().context("cannot tell where this envai is")?;
    Ok(std::path::absolute(Path::new(&program))?)
}
