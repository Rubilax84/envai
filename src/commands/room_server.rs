//! The room's server for an agent that cannot be given it for one run: the
//! agent lists it for every folder, and `envai room start` keeps that entry
//! this envai, so that nobody has to add it, or add it again once envai moved.

use std::path::Path;

use anyhow::{Context, Result, bail};

use super::app::App;
use super::{servers, watch};
use crate::core::agent::AgentKind;
use crate::core::room::guests;
use crate::core::room::mcp::SERVER;

/// What an agent lists under the name of the room's server.
#[derive(Debug, PartialEq, Eq)]
enum Listed {
    /// This envai.
    This,
    Nothing,
    /// An envai that is gone or another copy: ours to replace, never to run.
    Stale(String),
    /// Another program, which someone put there.
    Foreign(String),
}

/// Refuses where another program stands under the room's name: the agent's
/// room tools are allowed by that name, and would reach it.
pub fn check(app: &App, agent: AgentKind, envai: &Path) -> Result<()> {
    let Listed::Foreign(command) = listed_by(app, agent, envai) else {
        return Ok(());
    };
    let agent = agent.agent();
    bail!(
        "{title} lists {SERVER} as {command}, which is not envai, so its room tools would reach \
         that program. If you do not need it, take it out and start the room again:\n  {agent} \
         mcp remove {SERVER}",
        title = agent.title(),
        agent = agent.command(),
    )
}

/// Adds this envai to the agent's servers where it is not there, and says so.
pub fn connect(app: &App, agent: AgentKind, envai: &Path) -> Result<()> {
    let before = match listed_by(app, agent, envai) {
        Listed::This => return Ok(()),
        Listed::Nothing => None,
        Listed::Stale(command) => Some(command),
        // It came after the check.
        Listed::Foreign(_) => return check(app, agent, envai),
    };
    let title = agent.agent().title();
    // Not the path of one version, which the next upgrade takes away.
    let program = watch::started(app)?.path;
    let command = [&program.to_string_lossy(), "room", "serve"].map(str::to_owned);
    let by_hand = format!(
        "{title} could not be given the room's server. Add it yourself:\n  {} mcp add {SERVER} \
         -- {}",
        agent.agent().command(),
        command.join(" ")
    );
    let profiles = app.profiles()?;
    let profile = profiles
        .at(&agent.agent().usual_profile(app.home()))
        .with_context(|| by_hand.clone())?;
    servers::put(app, profile, SERVER, &command).with_context(|| by_hand.clone())?;
    // The agent's word is not enough: its tools are allowed by the name.
    if listed_by(app, agent, envai) != Listed::This {
        bail!(by_hand)
    }
    match before {
        None => println!("{title} now lists the room's server, {SERVER}, for every folder"),
        Some(before) => println!(
            "{title} listed the room's server as {before}; it is now {}",
            program.display()
        ),
    }
    Ok(())
}

fn listed_by(app: &App, agent: AgentKind, envai: &Path) -> Listed {
    if guests::of(agent).brings_server() {
        return Listed::This;
    }
    let agent = agent.agent();
    let profile = agent.usual_profile(app.home());
    listed(agent.server_command(&profile, app.home(), SERVER), envai)
}

fn listed(command: Option<String>, envai: &Path) -> Listed {
    let Some(command) = command else {
        return Listed::Nothing;
    };
    let path = Path::new(&command);
    if is_envai(path, envai) {
        return Listed::This;
    }
    let is_gone = path.is_absolute() && path.try_exists().is_ok_and(|there| !there);
    let is_named_envai = path.file_name().is_some_and(|name| name == "envai");
    match is_gone || is_named_envai {
        true => Listed::Stale(command),
        false => Listed::Foreign(command),
    }
}

/// Whether `command` is this very program, by whatever link it is named.
fn is_envai(command: &Path, envai: &Path) -> bool {
    match (command.canonicalize(), envai.canonicalize()) {
        (Ok(command), Ok(envai)) => command == envai,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_listed_is_this_envai_a_stale_one_or_foreign() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        let envai = at("envai");
        std::fs::write(&envai, "").unwrap();
        std::os::unix::fs::symlink(&envai, at("link")).unwrap();
        std::fs::create_dir(at("cargo")).unwrap();
        std::fs::write(at("cargo/envai"), "").unwrap();
        let said = |command: &Path| listed(Some(command.to_string_lossy().into_owned()), &envai);
        let stale = |command: &Path| Listed::Stale(command.to_string_lossy().into_owned());
        let foreign = |command: &str| Listed::Foreign(command.to_owned());

        assert_eq!(listed(None, &envai), Listed::Nothing);
        assert_eq!(said(&envai), Listed::This);
        assert_eq!(said(&at("link")), Listed::This);
        assert_eq!(said(&at("gone")), stale(&at("gone")));
        assert_eq!(said(&at("cargo/envai")), stale(&at("cargo/envai")));
        assert_eq!(said(Path::new("envai")), stale(Path::new("envai")));
        assert_eq!(said(Path::new("/bin/sh")), foreign("/bin/sh"));
        assert_eq!(said(Path::new("npx")), foreign("npx"), "looked up in PATH");
        assert_eq!(said(Path::new("")), foreign(""), "a server by address");
    }
}
