use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitStatus};

use anyhow::{Context, Result, bail};

use super::app::App;
use super::{config, update};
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
    refuse_to_hold(app, &nest, &app.cwd)?;
    let mut launch = ready(app, &nest, &app.cwd, args)?;
    warn_of(&launch);
    Err(launch.command.exec()).context("cannot start Claude")
}

/// Claude as it is without envai, whatever the terminal was told.
pub fn usual(cwd: &Path) -> Command {
    let mut claude = Command::new("claude");
    claude.current_dir(cwd).env_remove(CONFIG_DIR_VAR);
    claude
}

fn refuse_to_hold(app: &App, nest: &Nest, cwd: &Path) -> Result<()> {
    let config = app.record(nest)?.config;
    if !config.confine {
        return Ok(());
    }
    let root = nest.root();
    let folder = tilde(root, app.home());
    let why = if !confine::can_hold(root, app.home()) {
        format!("{folder} holds everything you have")
    } else if let Some(door) = app.doors()?.in_reach(root) {
        let door = tilde(&door, app.home());
        format!("from {folder} it could change {door} and let itself out")
    } else {
        return config::refuse_doors(app, nest, &config, cwd);
    };
    bail!(
        "{name} is confined to the folder it starts in, and {why}. \
         Start it in a project, or run envai config --profile {name} confine off",
        name = app.name(nest)?,
    )
}

/// A session, from which one comes back.
pub fn session(app: &App, nest: &Nest, cwd: &Path, args: &[OsString]) -> Result<ExitStatus> {
    refuse_to_hold(app, nest, cwd)?;
    let mut launch = ready(app, nest, cwd, args)?;
    warn_of(&launch);
    launch.command.status().context("cannot start Claude")
}

/// What is not as the person set it.
fn warn_of(launch: &Launch) {
    for name in &launch.shadowed {
        eprintln!("envai: the folder's own {name} is used instead of the base's");
    }
    for name in &launch.missing {
        eprintln!("envai: there is no MCP server {name} in this profile, it starts without");
    }
}

/// Runs the folder's Claude and comes back.
pub fn spawn(app: &App, nest: &Nest, cwd: &Path, args: &[&str]) -> Result<ExitStatus> {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let mut launch = ready(app, nest, cwd, &args)?;
    launch.command.status().context("cannot start Claude")
}

fn ready(app: &App, nest: &Nest, cwd: &Path, args: &[OsString]) -> Result<Launch> {
    update::make_ready(app, nest)?;
    prepare(app, nest, cwd, args)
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
