use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

use anyhow::{Context, Result, bail};

use super::app::App;
use super::strict::{Asked, Started};
use super::{before, codeglance, config, earlier, exposure, scan, strict, update};
use crate::core::agent::{AgentKind, Home};
use crate::core::claude::{CONFIG_DIR_VAR, Claude, usual_profile};
use crate::core::config::NestConfig;
use crate::core::confine;
use crate::core::fsutil::tilde;
use crate::core::ide;
use crate::core::launch::{self, Launch};
use crate::core::nest::Nest;
use crate::core::profile::NAME_VAR;
use crate::core::programs;
use crate::core::recall::earlier::VAR;
use crate::core::scan::escaped;

/// What a Claude is started with.
pub struct Start<'a> {
    /// The one that starts where the usual Claude is wanted; none for the
    /// one the terminal finds.
    usual: Option<&'a Path>,
    args: &'a [OsString],
    /// Variables of the outer Claude that are for this one.
    told: &'a [&'a str],
}

pub fn typed(args: &[OsString]) -> Start<'_> {
    Start {
        usual: None,
        args,
        told: &[],
    }
}

/// An editor names its own Claude, and tells the one it starts about itself.
pub fn for_ide(args: &[OsString]) -> Start<'_> {
    let (own, args) = ide::named_first(args);
    Start {
        usual: own,
        args,
        told: &ide::TOLD,
    }
}

/// Becomes the folder's Claude: signals, the terminal and the exit code are
/// its own.
pub fn exec(app: &App, profile: Option<&str>, start: Start) -> Result<()> {
    if app.wants_usual(profile)? {
        before_usual(app, &app.cwd, start.args)?;
        let mut claude = match start.usual {
            Some(own) => unmoved(own, &app.cwd),
            None => usual(&app.cwd),
        };
        let name = app.profiles()?.name_at(&usual_profile(app.home()));
        claude.env(NAME_VAR, name);
        return Err(claude.args(start.args).exec()).context("cannot start Claude");
    }
    let nest = app.target(profile)?;
    refuse_to_hold(app, &nest, &app.cwd)?;
    let asked = ask_strict(app, &nest, &app.cwd, start.args)?;
    let mut launch = ready(app, &asked, &nest, &app.cwd, start.args, start.told)?;
    warn_of(&launch);
    earlier::keep_current(app, &nest);
    tell_before(app, &nest, &app.cwd, start.args)?;
    Err(launch.command.exec()).context("cannot start Claude")
}

/// The profile `exec` starts Claude with: the usual one, or that of the
/// folder or of the name.
pub fn profile_of(app: &App, name: Option<&str>) -> Result<PathBuf> {
    match app.wants_usual(name)? {
        true => Ok(usual_profile(app.home())),
        false => Ok(app.target(name)?.profile()),
    }
}

/// What the person set for the profile `profile_of` gives; none for the
/// usual one, which is started as it is.
pub fn config_of(app: &App, name: Option<&str>) -> Result<Option<NestConfig>> {
    match app.wants_usual(name)? {
        true => Ok(None),
        false => Ok(Some(app.record(&app.target(name)?)?.config)),
    }
}

/// What envai keeps up to date in the usual profile before its Claude starts
/// in `cwd`, and what keeps it from starting: a strict folder, which the
/// usual profile never holds, or instructions with a danger.
pub fn before_usual(app: &App, cwd: &Path, args: &[OsString]) -> Result<()> {
    let asked = strict::refuse_unheld(app, AgentKind::Claude, cwd, None)?;
    let profile = usual_profile(app.home());
    keep_codeglance_current(app, &profile);
    scan::guard(app, &asked, AgentKind::Claude, &profile, cwd, args)?;
    let start = exposure::Start {
        agent: AgentKind::Claude,
        profile: &profile,
        cwd,
        only: None,
    };
    before::tell(app, &start, args);
    Ok(())
}

/// codeglance's entries as this envai writes them; a Claude starts either way.
fn keep_codeglance_current(app: &App, profile: &Path) {
    if let Err(error) = codeglance::keep_hook_current(app, profile) {
        eprintln!("envai: codeglance's settings were left as they were: {error:#}");
    }
    if let Err(error) = codeglance::keep_approval_current(app, profile) {
        eprintln!("envai: codeglance's tools were left as they were: {error:#}");
    }
}

/// Claude as it is without envai, whatever the terminal was told.
pub fn usual(cwd: &Path) -> Command {
    unmoved(&programs::here(Claude.command()), cwd)
}

fn unmoved(program: &Path, cwd: &Path) -> Command {
    let mut claude = Command::new(program);
    claude.current_dir(cwd);
    claude.env_remove(CONFIG_DIR_VAR).env_remove(VAR);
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
    let asked = ask_strict(app, nest, cwd, args)?;
    let mut launch = ready(app, &asked, nest, cwd, args, &[])?;
    warn_of(&launch);
    earlier::keep_current(app, nest);
    tell_before(app, nest, cwd, args)?;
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
    for what in &launch.opened {
        let what = escaped(what);
        eprintln!("envai: Claude's sandbox is wider than sandbox-commands sets it: {what}");
    }
}

/// What it starts among: of the MCP servers, those it may have.
fn tell_before(app: &App, nest: &Nest, cwd: &Path, args: &[OsString]) -> Result<()> {
    let config = app.record(nest)?.config.in_folder(cwd);
    let config = &config;
    strict::tell_outside(app, cwd, &Started { nest, config, args });
    let start = exposure::Start {
        agent: AgentKind::Claude,
        profile: &nest.profile(),
        cwd,
        only: config.allow_mcp.as_deref(),
    };
    before::tell(app, &start, args);
    Ok(())
}

/// Runs the profile's Claude to sign in or out, and comes back.
pub fn sign(app: &App, nest: &Nest, cwd: &Path, args: &[&str]) -> Result<ExitStatus> {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let mut launch = ready(app, &Asked::of_signing(), nest, cwd, &args, &[])?;
    launch.command.status().context("cannot start Claude")
}

fn ask_strict(app: &App, nest: &Nest, cwd: &Path, args: &[OsString]) -> Result<Asked> {
    let config = app.record(nest)?.config.in_folder(cwd);
    let config = &config;
    let started = Started { nest, config, args };
    strict::refuse_unheld(app, AgentKind::Claude, cwd, Some(started))
}

fn ready(
    app: &App,
    asked: &Asked,
    nest: &Nest,
    cwd: &Path,
    args: &[OsString],
    told: &[&str],
) -> Result<Launch> {
    update::make_ready(app, nest)?;
    keep_codeglance_current(app, &nest.profile());
    let mut launch = prepare(app, nest, cwd, args, told)?;
    // What the settings add to every start names files to read as well.
    let set = app
        .record(nest)?
        .config
        .args
        .into_iter()
        .map(OsString::from);
    let all: Vec<OsString> = set.chain(args.iter().cloned()).collect();
    scan::guard(app, asked, AgentKind::Claude, &nest.profile(), cwd, &all)?;
    launch.command.env(NAME_VAR, app.name(nest)?);
    Ok(launch)
}

/// Where nobody asked for a profile of the folder's own, the folder is read
/// the way Claude always reads it, its parents included.
fn prepare(app: &App, nest: &Nest, cwd: &Path, args: &[OsString], told: &[&str]) -> Result<Launch> {
    let mut record = app.record(nest)?;
    let told = told.iter().map(|name| name.to_string());
    record.config.env_keep.extend(told);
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
