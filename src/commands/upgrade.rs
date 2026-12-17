use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};

use super::app::App;
use super::watch;
use crate::core::claude::SANDBOX_VAR;
use crate::core::installed::Installed;
use crate::core::newest::is_silenced;
use crate::core::own_signing::OwnSigning;
use crate::core::release::Version;
use crate::core::upgrade::{self as own, GitLab, Place};

pub fn run(app: &App) -> Result<()> {
    match bring(app)? {
        Some((version, _)) => println!("envai {version} is here"),
        None => println!("envai {} is the newest", Version::of_envai()),
    }
    Ok(())
}

/// The newer envai and what starts it, if there was one to bring. Not from
/// inside Claude's sandbox, for the command and the dashboard alike.
fn bring(app: &App) -> Result<Option<(Version, PathBuf)>> {
    if std::env::var_os(SANDBOX_VAR).is_some() {
        bail!(
            "Claude's sandbox keeps envai from replacing itself. \
             Run envai upgrade in a terminal of your own"
        )
    }
    let releases = GitLab::default();
    let newest = own::known(&app.paths).learn(&releases)?;
    if newest <= Version::of_envai() {
        return Ok(None);
    }
    let program = std::env::current_exe().and_then(|program| program.canonicalize());
    let program = program.context("cannot tell where this envai is")?;
    println!("Bringing envai {newest}");
    let signing = OwnSigning::envai();
    let place = Place::of(&program, app.home());
    let program = place.replace(&releases, signing.as_ref(), &newest)?;
    watch::repoint(app, &program);
    Ok(Some((newest, program)))
}

/// For the dashboard, which goes on as the newer one.
pub fn become_newer(app: &App) -> Result<String> {
    match bring(app)? {
        Some((_, program)) => go_on_as(&program),
        None => Ok("envai is the newest".into()),
    }
}

/// The dashboard starts over as `program`; it comes back only if it cannot.
fn go_on_as(program: &Path) -> Result<String> {
    Err(Command::new(program).exec()).context("cannot start the new envai")
}

/// The dashboard starts over as what is on disk under its name now.
pub fn restart() -> Result<String> {
    go_on_as(&started_by().context("cannot tell where this envai is")?)
}

/// This envai under the name it was started by, to be watched for another.
pub fn this_one() -> Option<Installed> {
    Some(Installed::at(started_by().ok()?, Version::of_envai()))
}

/// Not its real name: a link of Homebrew's turns to the newer one, a file is
/// replaced where it is.
fn started_by() -> std::io::Result<PathBuf> {
    std::env::current_exe().and_then(std::path::absolute)
}

/// What is known already. Nobody waits for a network to see their profiles.
pub fn known(app: &App) -> Option<Version> {
    let newer = || own::known(&app.paths).newer_than(&Version::of_envai());
    (!is_silenced()).then(newer).flatten()
}

/// Asks beside the dashboard, once a day, and answers when it knows.
pub fn watch(app: &App) -> Receiver<Version> {
    if is_silenced() {
        return channel().1;
    }
    let newer = |newest: &Version| *newest > Version::of_envai();
    own::known(&app.paths).watch(GitLab::default(), SystemTime::now(), newer)
}
