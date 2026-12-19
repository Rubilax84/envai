//! An MCP server put into a profile, or taken out of it, through the agent's
//! own command, so that its file stays the agent's to write.

use std::ffi::OsString;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use super::app::App;
use super::outside;
use super::run;
use crate::core::launch;
use crate::core::profile::{Kind, Profile};

const NO_CLAUDE: &str = "this profile has no Claude of its own yet: start it once, then try again";

/// The server `name`, started by `command`, for every folder of the profile.
/// One of that name is taken out first: an agent adds no name twice.
pub fn put(app: &App, profile: &Profile, name: &str, command: &[String]) -> Result<()> {
    let agent = profile.agent.agent();
    if agent.lists_server(&profile.home, app.home(), name) {
        take_out(app, profile, name)?;
    }
    ask(app, profile, &agent.add_server(name, command))
}

pub fn take_out(app: &App, profile: &Profile, name: &str) -> Result<()> {
    ask(app, profile, &profile.agent.agent().remove_server(name))
}

/// The agent of the profile told `args`, its answer kept off the screen.
fn ask(app: &App, profile: &Profile, args: &[String]) -> Result<()> {
    let mut command = agent_command(app, profile, args)?;
    let said = command
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("cannot start {}", profile.agent.agent().command()))?;
    if !said.status.success() {
        let why = String::from_utf8_lossy(&said.stderr);
        bail!("{} said: {}", profile.agent.agent().title(), why.trim())
    }
    Ok(())
}

/// The profile's own agent, the way envai starts it, with `args`. Asked
/// from the home folder, as a login is: no folder's settings are read.
fn agent_command(app: &App, profile: &Profile, args: &[String]) -> Result<Command> {
    if profile.starts_own_command() {
        outside::ready(profile.agent, app.home())?;
    }
    if let Some(outside) = profile.agent.outside() {
        let mut command = outside.at_work(&profile.home, app.home(), app.home());
        command.args(args);
        return Ok(command);
    }
    if profile.kind == Kind::Usual {
        let mut claude = run::usual(app.home());
        claude.args(args);
        return Ok(claude);
    }
    let nest = app.nest_in(profile, app.home()).context(NO_CLAUDE)?;
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let record = app.record(&nest)?;
    let ready = launch::prepare(
        &nest,
        &record,
        &app.paths,
        nest.root(),
        &args,
        std::env::vars_os(),
    )?;
    Ok(ready.command)
}
