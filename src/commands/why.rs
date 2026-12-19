use std::path::{Path, PathBuf};

use anyhow::Result;

use super::app::App;
use super::show;
use crate::core::fsutil::expand_home;
use crate::core::why::explain;
use crate::ui::report;

pub fn run(app: &App, profile: Option<&str>, path: &str) -> Result<()> {
    if usual_asked(app, profile)? {
        println!("{}", report::unlimited("your usual Claude"));
        return Ok(());
    }
    let nest = app.target(profile)?;
    let config = app.record(&nest)?.config;
    let name = app.name(&nest)?;
    if !config.confine {
        let said = match config.sandbox_commands {
            true => report::only_commands_held(&name),
            false => report::unlimited(&name),
        };
        println!("{said}");
        return Ok(());
    }
    let path = real(&app.cwd.join(expand_home(path, app.home())));
    let cwd = match app.cwd.starts_with(nest.root()) {
        true => &app.cwd,
        false => nest.root(),
    };
    let answer = explain(&path, &nest, &config, &app.paths, cwd);
    println!("{}", report::why(&name, &path, cwd, &answer, app.home()));
    Ok(())
}

/// The usual Claude, by its name or, with none named, as the Claude
/// `envai current` names here. `status` and `run` keep their own reading.
fn usual_asked(app: &App, profile: Option<&str>) -> Result<bool> {
    match profile {
        Some(_) => app.wants_usual(profile),
        None => Ok(show::usual_here(app, &app.profiles()?)?.is_some()),
    }
}

/// What is not there yet lies in a folder that is.
fn real(path: &Path) -> PathBuf {
    match (path.canonicalize(), path.parent(), path.file_name()) {
        (Ok(real), ..) => real,
        (Err(_), Some(dir), Some(name)) => real(dir).join(name),
        _ => path.into(),
    }
}
