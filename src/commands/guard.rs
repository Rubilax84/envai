//! `envai guard`: a journal of what agents are about to run that the scan's
//! rules would mind, or that goes outside this computer. It asks nothing and stops nothing.

use std::time::{Instant, SystemTime};

use anyhow::Result;
use clap::Args;

use super::app::App;
use super::hooked;
use crate::core::agent::AgentKind;
use crate::core::fsutil::{read_or_empty, rewrite, tilde};
use crate::core::guard::journal::{Journal, Record};
use crate::core::guard::summary::Summary;
use crate::core::guard::{Call, hook, weigh};
use crate::core::paths::Paths;
use crate::ui;

#[derive(Args)]
pub struct GuardArgs {
    /// Keep the journal for a profile's agent, or stop; without it, show
    /// where it is kept and what is in it
    #[arg(value_parser = ["on", "off"])]
    state: Option<String>,
    /// The profile, by default the one of this folder
    profile: Option<String>,
    /// One call an agent is about to make, on stdin; its hook runs this
    #[arg(long, hide = true, conflicts_with_all = ["state", "profile"])]
    pub event: Option<AgentKind>,
}

pub fn run(app: &App, args: &GuardArgs) -> Result<()> {
    match args.state.as_deref() {
        Some(state) => set(app, state == "on", args.profile.as_deref()),
        None => show(app),
    }
}

/// Notes one call and lets it go on as it would have, whatever happens
/// here: an agent is never stopped by a journal that cannot be written.
pub fn event(agent: AgentKind) {
    let _ = note(agent);
    if agent == AgentKind::Antigravity {
        println!("{}", hook::ANTIGRAVITY_ANSWER);
    }
}

fn note(agent: AgentKind) -> Option<()> {
    let call = Call::read(agent, &hooked::event()?)?;
    let paths = Paths::from_env().ok()?;
    let started = Instant::now();
    let weighed = weigh(&call.act, &paths.home, call.folder.as_deref());
    let now = SystemTime::now();
    let record = Record::of(&call, &weighed, now, started.elapsed())?;
    Journal::new(&paths.config_dir).add(&record, now).ok()
}

fn set(app: &App, on: bool, name: Option<&str>) -> Result<()> {
    let profile = hooked::profile(app, name)?;
    let agent = profile.agent;
    let file = hook::file(agent, &profile.home, app.home());
    let program = hooked::program()?;
    rewrite(&file, |before| match on {
        true => hook::with(agent, before, &program),
        false => hook::without(agent, before),
    })?;
    let (name, file) = (&profile.name, tilde(&file, app.home()));
    if !on {
        println!("guard is off for {name} ({file})");
        return Ok(());
    }
    println!("guard is on for {name} ({file}): it keeps a journal and asks nothing");
    if agent == AgentKind::Codex {
        println!("Codex runs a new hook only once you trust it: open /hooks in it");
    }
    println!("envai guard shows what it noticed");
    Ok(())
}

fn show(app: &App) -> Result<()> {
    for profile in &app.profiles()?.list {
        let file = hook::file(profile.agent, &profile.home, app.home());
        let text = read_or_empty(&file).unwrap_or_default();
        let is_on = hook::is_on(profile.agent, &text);
        let agent = profile.agent.agent().title();
        println!("{}", ui::guard::state(&profile.name, agent, is_on));
        if hook::is_older(profile.agent, &text) {
            println!("{}", ui::guard::older(&profile.name));
        }
    }
    let journal = Journal::new(&app.paths.config_dir);
    let mut days = Vec::new();
    for day in journal.days()? {
        days.push(journal.of_day(&day)?);
    }
    println!("\n{}", ui::guard::journal(&Summary::of(days)));
    Ok(())
}
