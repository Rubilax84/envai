//! When a profile's agent asks the person before it acts outside its
//! sandbox: `envai approval [ask|usual] [profile]`. What is written is the
//! agent's own file, through `core::asking`; there is no state of envai's
//! own, so the list is what the files say.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::app::App;
use crate::core::agent::{AgentKind, AskPolicy};
use crate::core::asking::{self, Policy};
use crate::core::fsutil::{read_or_empty, rewrite};
use crate::core::profile::Profile;

/// `envai approval [ask|usual] [profile]`.
pub fn run(app: &App, setting: Option<&str>, name: Option<&str>) -> Result<()> {
    let Some(setting) = setting else {
        println!("{}", listed(app)?);
        return Ok(());
    };
    let policy = asking::parse(setting)?;
    let home = match name {
        Some(name) => app.profiles()?.named(name)?.home.clone(),
        None => started_here(app)?,
    };
    println!("{}", switch(app, &home, policy)?);
    Ok(())
}

/// Each profile whose agent can be told, with what its file says, and
/// which agents cannot, once.
fn listed(app: &App) -> Result<String> {
    let mut lines = Vec::new();
    for profile in &app.profiles()?.list {
        let Some(agent) = profile.agent.asks() else {
            continue;
        };
        let said = match read_or_empty(&profile.home.join(agent.policy_file())) {
            Ok(text) => agent.policy_of(&text),
            Err(error) => Err(error),
        };
        lines.push(match said {
            Ok(seen) => format!("  {}  {seen}", profile.name),
            Err(error) => format!("  {}  unreadable, left alone: {error:#}", profile.name),
        });
    }
    if lines.is_empty() {
        lines.push(format!("no profile of {} here", agents_that(true)));
    }
    let others = agents_that(false);
    if !others.is_empty() {
        lines.push(format!("{others} cannot be told this yet"));
    }
    Ok(lines.join("\n"))
}

/// The titles of the agents that can be told (or cannot), as a sentence's part.
fn agents_that(can: bool) -> String {
    let titles: Vec<_> = AgentKind::ALL
        .into_iter()
        .filter(|kind| kind.asks().is_some() == can)
        .map(|kind| kind.agent().title())
        .collect();
    titles.join(", ")
}

/// `policy` set in the file of the profile at `home` (none: envai's line
/// out), from the agent's next start.
fn switch(app: &App, home: &Path, policy: Option<Policy>) -> Result<String> {
    let profiles = app.profiles()?;
    let profile = profiles.at(home).context("that profile is gone")?;
    let agent = told(profile)?;
    let file = profile.home.join(agent.policy_file());
    let written = rewrite(&file, |before| agent.with_policy(before, policy))?;
    let name = &profile.name;
    Ok(match (policy, written) {
        (Some(_), true) => {
            format!("{name} asks before it acts outside its sandbox: from its next start")
        }
        (Some(_), false) => format!("{name} already asks: nothing changed"),
        (None, true) => format!("{name} is back to its agent's own default: from its next start"),
        (None, false) => format!("{name} already has its agent's own default: nothing changed"),
    })
}

/// The profile that starts in this folder for an agent that can be told:
/// Claude's, the one `place` gives, may be one that cannot.
fn started_here(app: &App) -> Result<PathBuf> {
    for kind in AgentKind::ALL
        .into_iter()
        .filter(|kind| kind.asks().is_some())
    {
        if let Some(place) = app.place_of(kind)? {
            return Ok(place.profile);
        }
    }
    bail!("no {} starts here: name the profile", agents_that(true))
}

/// The profile's agent as one that can be told, or an error naming it.
fn told(profile: &Profile) -> Result<&'static dyn AskPolicy> {
    match profile.agent.asks() {
        Some(agent) => Ok(agent),
        None => bail!(
            "{} cannot be told when to ask yet; only {} can",
            profile.agent.agent().title(),
            agents_that(true)
        ),
    }
}
