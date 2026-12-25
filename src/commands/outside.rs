//! What envai does with a profile of an agent it only starts, such as Codex
//! or Antigravity: starts it, signs it in and out and says how it is signed in.
//! The agent keeps everything else as it is.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::process::ExitStatus;

use anyhow::{Context, Result, bail};
use serde_json::json;

use super::app::App;
use super::{before, codeglance, exposure, scan, strict};
use crate::core::agent::{AgentKind, Outside, SignsIn};
use crate::core::profile::{Kind, NAME_VAR, Profile};
use crate::ui::{report, theme};

/// The agent at work in `profile`, started in `cwd`, where it is installed.
fn at_work(
    app: &App,
    agent: AgentKind,
    profile: &Path,
    cwd: &Path,
    args: &[OsString],
) -> Result<Command> {
    let outside = of(agent)?;
    ready(agent, app.home())?;
    let asked = strict::refuse_unheld(app, agent, cwd, None)?;
    if let Err(error) = codeglance::keep_approval_current(app, profile) {
        eprintln!("envai: codeglance's tools were left as they were: {error:#}");
    }
    scan::guard(app, &asked, agent, profile, cwd, args)?;
    let start = exposure::Start {
        agent,
        profile,
        cwd,
        only: None,
    };
    before::tell(app, &start, args);
    let mut started = outside.at_work(profile, app.home(), cwd);
    started.env(NAME_VAR, app.profiles()?.name_at(profile));
    Ok(started)
}

/// Stops before a start that could only fail: the agent's own command is
/// not installed, and the person is told how it is.
pub fn ready(agent: AgentKind, home: &Path) -> Result<()> {
    if agent.is_installed(std::env::var_os("PATH"), home) {
        return Ok(());
    }
    let agent = agent.agent();
    bail!(
        "{} is not installed. Install it with: {} (or press enter on its profile in the dashboard)",
        agent.title(),
        agent.getting().line()
    )
}

/// What envai does with the agent of this profile, which it only starts.
fn of(agent: AgentKind) -> Result<&'static dyn Outside> {
    agent.outside().with_context(|| {
        format!(
            "envai looks after {} profiles itself",
            agent.agent().title()
        )
    })
}

/// How envai signs the agent's profiles in and out, where it may.
fn signing(agent: AgentKind) -> Result<&'static dyn SignsIn> {
    agent.signs_in().with_context(|| {
        let agent = agent.agent();
        format!(
            "{} keeps one login for the whole computer: sign in and out in {} itself",
            agent.title(),
            agent.command()
        )
    })
}

/// Becomes the agent of the named profile, or of the folder: signals, the
/// terminal and the exit code are its own.
pub fn exec(app: &App, agent: AgentKind, name: Option<&str>, args: &[OsString]) -> Result<()> {
    let outside = of(agent)?;
    let profile = profile_of(app, agent, name)?;
    let mut started = at_work(app, agent, &profile, &app.cwd, args)?;
    Err(started.args(args).exec()).with_context(|| format!("cannot start {}", outside.title()))
}

/// The profile `exec` starts the agent with: the named one, else the
/// folder's, else the one the terminal names.
pub fn profile_of(app: &App, agent: AgentKind, name: Option<&str>) -> Result<PathBuf> {
    let profile = match name {
        Some(name) => Some(named(app, agent, name)?.home),
        None => app.place_of(agent)?.map(|place| place.profile),
    };
    match profile.or_else(|| app.named_by(agent)) {
        Some(profile) => Ok(profile),
        None => app.nothing_here(agent),
    }
}

/// A session in `folder`, from which one comes back.
pub fn open(app: &App, profile: &Profile, folder: &Path, args: &[OsString]) -> Result<ExitStatus> {
    session(app, profile.agent, &profile.home, folder, args)
}

/// The first session of an agent never started: it makes its usual profile
/// itself, as without envai.
pub fn first(app: &App, agent: AgentKind, folder: &Path) -> Result<ExitStatus> {
    let usual = of(agent)?.usual_profile(app.home());
    session(app, agent, &usual, folder, &[])
}

fn session(
    app: &App,
    agent: AgentKind,
    profile: &Path,
    folder: &Path,
    args: &[OsString],
) -> Result<ExitStatus> {
    let opened = at_work(app, agent, profile, folder, args)?
        .args(args)
        .status();
    opened.with_context(|| format!("cannot start {}", agent.agent().title()))
}

/// The named profile, which must be of `agent`.
fn named(app: &App, agent: AgentKind, name: &str) -> Result<Profile> {
    let profile = app.profiles()?.named(name)?.clone();
    if profile.agent != agent {
        bail!(
            "{name} is a profile of {}, not of {}",
            profile.agent.agent().title(),
            agent.agent().title()
        )
    }
    Ok(profile)
}

/// The usual profile is signed in and out by the agent itself, as without
/// envai.
fn refuse_usual(profile: &Profile, outside: &dyn Outside) -> Result<()> {
    if profile.kind == Kind::Usual {
        bail!(
            "this is your usual {}. envai leaves it as it is: use {} itself",
            outside.title(),
            outside.command()
        )
    }
    Ok(())
}

pub fn login(app: &App, profile: &Profile) -> Result<()> {
    let outside = of(profile.agent)?;
    refuse_usual(profile, outside)?;
    let signing = signing(profile.agent)?;
    ready(profile.agent, app.home())?;
    if let Some(note) = signing.before_sign_in() {
        println!("{note}");
    }
    if !signing.sign_in(&profile.home, app.home())? {
        bail!(
            "{} did not sign in. Try again with envai login {}",
            outside.title(),
            profile.name
        )
    }
    let how = outside.how_signed_in(&profile.home, app.home())?;
    let with = how.map_or(String::new(), |how| format!(" with {how}"));
    println!("{} {}{with}", theme::good("✓ Signed in to"), profile.name);
    Ok(())
}

pub fn logout(app: &App, profile: &Profile) -> Result<()> {
    let outside = of(profile.agent)?;
    refuse_usual(profile, outside)?;
    signing(profile.agent)?.sign_out(&profile.home, app.home())
}

pub fn sign_out(app: &App, agent: AgentKind, profile: &Path) -> Result<()> {
    signing(agent)?.sign_out(profile, app.home())
}

pub fn status(app: &App, profile: &Profile, json: bool) -> Result<()> {
    let outside = of(profile.agent)?;
    let how = outside.how_signed_in(&profile.home, app.home())?;
    let folders: Vec<&Path> = profile.folders.keys().map(PathBuf::as_path).collect();
    if json {
        let status = json!({
            "agent": profile.agent, "profile": profile.home, "login": how, "folders": folders,
        });
        println!("{}", serde_json::to_string_pretty(&status)?);
        return Ok(());
    }
    let page = report::plain_status(
        &profile.name,
        outside.title(),
        &profile.home,
        how.as_deref(),
        &folders,
        app.home(),
    );
    println!("{page}");
    Ok(())
}

/// A profile envai made, ready to sign in.
pub fn add(app: &App, agent: AgentKind, name: &str, home: PathBuf, no_login: bool) -> Result<()> {
    let profile = Profile {
        agent,
        name: name.into(),
        kind: Kind::Made,
        home,
        identity: Default::default(),
        record: None,
        folders: Default::default(),
        is_default: false,
    };
    if !no_login && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        login(app, &profile)?;
    }
    app.make_typing_work();
    println!(
        "Go to a folder and run {}",
        theme::accent(format!("envai use {name}"))
    );
    Ok(())
}
