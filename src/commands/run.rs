use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::ExitStatus;

use anyhow::{Context, Result};

use super::app::App;
use crate::core::launch::{self, Launch};
use crate::core::nest::Nest;

/// Becomes the folder's Claude: signals, the terminal and the exit code are
/// its own.
pub fn exec(app: &App, args: &[OsString]) -> Result<()> {
    let nest = app.here()?;
    let mut launch = prepare(app, &nest, &app.cwd, args)?;
    for name in &launch.shadowed {
        eprintln!("claude-nest: the folder's own {name} is used instead of the base's");
    }
    Err(launch.command.exec()).context("cannot start Claude")
}

/// Runs the folder's Claude and comes back.
pub fn spawn(app: &App, nest: &Nest, cwd: &Path, args: &[&str]) -> Result<ExitStatus> {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let mut launch = prepare(app, nest, cwd, &args)?;
    launch.command.status().context("cannot start Claude")
}

fn prepare(app: &App, nest: &Nest, cwd: &Path, args: &[OsString]) -> Result<Launch> {
    let record = app.record(nest)?;
    let launch = launch::prepare(nest, &record, &app.paths, cwd, args, std::env::vars_os())?;
    if let Some(stamp) = launch.moved.clone() {
        app.change(nest, |record| {
            if let Some(installed) = &mut record.installed {
                installed.stamp = stamp;
            }
            Ok(())
        })?;
    }
    Ok(launch)
}
