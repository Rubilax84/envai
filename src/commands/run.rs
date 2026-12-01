use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitStatus};

use anyhow::{Context, Result, bail};

use super::app::App;
use super::update;
use crate::core::config::CONFIG_DIR_VAR;
use crate::core::confine;
use crate::core::fsutil::tilde;
use crate::core::launch::{self, Launch};
use crate::core::nest::Nest;

/// Becomes the folder's Claude: signals, the terminal and the exit code are
/// its own.
pub fn exec(app: &App, profile: Option<&str>, args: &[OsString]) -> Result<()> {
    if app.wants_usual(profile)? {
        return Err(usual(&app.cwd).args(args).exec()).context("cannot start Claude");
    }
    let nest = app.target(profile)?;
    refuse_all_of_home(app, &nest)?;
    update::make_ready(app, &nest)?;
    let mut launch = prepare(app, &nest, &app.cwd, args)?;
    for name in &launch.shadowed {
        eprintln!("envai: the folder's own {name} is used instead of the base's");
    }
    Err(launch.command.exec()).context("cannot start Claude")
}

/// Claude as it is without envai, whatever the terminal was told.
pub fn usual(cwd: &Path) -> Command {
    let mut claude = Command::new("claude");
    claude.current_dir(cwd).env_remove(CONFIG_DIR_VAR);
    claude
}

fn refuse_all_of_home(app: &App, nest: &Nest) -> Result<()> {
    let root = nest.root();
    if !app.record(nest)?.config.confine || confine::can_hold(root, app.home()) {
        return Ok(());
    }
    bail!(
        "{name} is confined to the folder it starts in, and {} holds everything you have. \
         Start it in a project, or run envai config --profile {name} confine off",
        tilde(root, app.home()),
        name = app.name(nest)?,
    )
}

/// A session, from which one comes back.
pub fn session(app: &App, nest: &Nest, cwd: &Path) -> Result<ExitStatus> {
    refuse_all_of_home(app, nest)?;
    spawn(app, nest, cwd, &[])
}

/// Runs the folder's Claude and comes back.
pub fn spawn(app: &App, nest: &Nest, cwd: &Path, args: &[&str]) -> Result<ExitStatus> {
    update::make_ready(app, nest)?;
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let mut launch = prepare(app, nest, cwd, &args)?;
    launch.command.status().context("cannot start Claude")
}

/// Where nobody asked for a profile of the folder's own, the folder is read
/// the way Claude always reads it, its parents included.
fn prepare(app: &App, nest: &Nest, cwd: &Path, args: &[OsString]) -> Result<Launch> {
    let mut record = app.record(nest)?;
    if nest.is_shared() && !app.store.load()?.folders.contains_key(nest.root()) {
        record.config.inherit = true;
    }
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
