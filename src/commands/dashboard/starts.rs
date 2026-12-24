//! An agent started from the dashboard, from which one comes back to it.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitStatus;

use anyhow::{Context, Result, bail};

use super::pause::wait_for_enter;
use crate::commands::app::App;
use crate::commands::{autorun, outside, run as launch};
use crate::core::agent::AgentKind;
use crate::core::profile::{NAME_VAR, Profile};
use crate::core::talks::Talk;
use crate::ui::wizard;

/// The selected Claude in the folder the person is in, or in one of its own
/// when that is the home folder.
pub fn open(app: &App, home: &Path) -> Result<String> {
    let profiles = app.profiles()?;
    let profile = profiles.at(home).context("that profile is gone")?;
    let choices = profile.choices(&app.cwd, app.home());
    let Some(folder) = wizard::place(&choices, app.home())? else {
        return Ok("Nothing was started".into());
    };
    start(app, profile, &folder, &[])
}

/// A conversation goes on where it was.
pub fn resume(app: &App, home: &Path, talk: &Talk) -> Result<String> {
    let profiles = app.profiles()?;
    let profile = profiles.at(home).context("that profile is gone")?;
    let args = resume_args(profile.agent, &talk.id)?;
    start(app, profile, &talk.folder, &args)
}

fn resume_args(agent: AgentKind, id: &str) -> Result<[&str; 2]> {
    if !crate::core::talks::is_an_id(id) {
        bail!("invalid session id")
    }
    let command = match agent {
        AgentKind::Codex => "resume",
        AgentKind::Claude => "--resume",
        AgentKind::Antigravity => bail!("this agent has no history"),
    };
    Ok([command, id])
}

fn start(app: &App, profile: &Profile, folder: &Path, args: &[&str]) -> Result<String> {
    let args: Vec<_> = args.iter().map(OsString::from).collect();
    let real = folder.canonicalize();
    let folder = real.as_deref().unwrap_or(folder);
    if !profile.agent.agent().is_managed() {
        let ended = outside::open(app, profile, folder, &args)?;
        return back(app, &profile.name, folder, ended);
    }
    match app.nest_in(profile, folder) {
        Some(nest) => {
            let inside = folder.starts_with(nest.root());
            let cwd = if inside { folder } else { nest.root() };
            let ended = launch::session(app, &nest, cwd, &args)?;
            back(app, &profile.name, cwd, ended)
        }
        None => {
            launch::before_usual(app, folder, &[])?;
            let mut claude = launch::usual(folder);
            claude.env(NAME_VAR, &profile.name);
            let ended = claude.args(args).status().context("cannot start Claude")?;
            back(app, &profile.name, folder, ended)
        }
    }
}

/// The first session of an agent never started, in the folder the person is
/// in.
pub fn first(app: &App, kind: AgentKind) -> Result<String> {
    let ended = outside::first(app, kind, &app.cwd)?;
    back(app, kind.agent().title(), &app.cwd, ended)
}

/// Back from a session in `cwd`: what the agent left there that runs by
/// itself is told before the dashboard takes the screen again. An agent that
/// failed said why on the screen.
fn back(app: &App, name: &str, cwd: &Path, ended: ExitStatus) -> Result<String> {
    let told = autorun::tell(app, cwd);
    if let Some(code) = failed(ended) {
        bail!("{name} ended with an error (exit {code})")
    }
    if told {
        wait_for_enter()?;
    }
    Ok(format!("Back from {name}"))
}

/// What a program stopped by Ctrl-C ends with.
const INTERRUPTED: i32 = 130;

/// The code of an agent that ended by an error of its own: not one a person
/// or a signal stopped.
fn failed(ended: ExitStatus) -> Option<i32> {
    ended.code().filter(|code| ![0, INTERRUPTED].contains(code))
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;

    use super::*;

    #[test]
    fn codex_resume_accepts_only_plain_ids() {
        for id in ["", "-x", "a b", "a/b", "é"] {
            assert!(resume_args(AgentKind::Codex, id).is_err());
        }
        assert_eq!(
            resume_args(AgentKind::Claude, "a-9").unwrap(),
            ["--resume", "a-9"]
        );
        assert_eq!(
            resume_args(AgentKind::Codex, "a-9").unwrap(),
            ["resume", "a-9"]
        );
        assert!(resume_args(AgentKind::Antigravity, "a-9").is_err());
    }

    #[test]
    fn only_an_error_of_its_own_is_a_failure() {
        let ended = |raw| failed(ExitStatus::from_raw(raw));
        assert_eq!(ended(0), None);
        assert_eq!(ended(1 << 8), Some(1));
        assert_eq!(ended(INTERRUPTED << 8), None);
        assert_eq!(ended(2), None, "stopped by a signal");
    }
}
