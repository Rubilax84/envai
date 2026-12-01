use std::path::{Path, PathBuf};

use anyhow::Result;

use super::app::App;
use crate::core::fsutil::expand_home;
use crate::core::why::explain;
use crate::ui::report;

pub fn run(app: &App, profile: Option<&str>, path: &str) -> Result<()> {
    if app.wants_usual(profile)? {
        println!("{}", report::unlimited("your usual Claude"));
        return Ok(());
    }
    let nest = app.target(profile)?;
    let config = app.record(&nest)?.config;
    let name = app.name(&nest)?;
    if !config.confine {
        println!("{}", report::unlimited(&name));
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

/// What is not there yet lies in a folder that is.
fn real(path: &Path) -> PathBuf {
    match (path.canonicalize(), path.parent(), path.file_name()) {
        (Ok(real), ..) => real,
        (Err(_), Some(dir), Some(name)) => real(dir).join(name),
        _ => path.into(),
    }
}
