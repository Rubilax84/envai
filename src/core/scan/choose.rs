//! Who judges, as a person set it: an agent named, a local model, or, on
//! `auto`, the agent that starts if it is installed and signed in, else
//! the first other one that is.

use std::ffi::OsString;
use std::path::Path;

use super::cli::Cli;
use super::judge::Model;
use super::local::Local;
use super::read;
use super::settings::{Choice, Settings};
use crate::core::agent::AgentKind;
use crate::core::identity::{Identity, Login, Logins};

/// What there is to ask with.
pub struct Ground<'a> {
    pub home: &'a Path,
    /// The `PATH` variable.
    pub path: Option<OsString>,
    pub logins: &'a dyn Logins,
}

/// The judge set, for `launched` starting with `profile`: none where it is
/// off, why there is none where it cannot be had.
pub fn judge(
    settings: &Settings,
    launched: AgentKind,
    profile: &Path,
    ground: &Ground,
) -> Option<Result<Box<dyn Model>, String>> {
    let picked = match settings.judge {
        Choice::Off => return None,
        Choice::Local => local(settings),
        Choice::Auto => {
            let order = std::iter::once(launched).chain(AgentKind::ALL);
            let found = order.filter_map(|agent| ready(agent, launched, profile, ground).ok());
            let first = found.into_iter().next();
            first
                .map(|it| Box::new(it) as Box<dyn Model>)
                .ok_or_else(|| "no judge available".to_owned())
        }
        named => {
            let agent = named.agent().unwrap_or(AgentKind::Claude);
            ready(agent, launched, profile, ground).map(|mut cli| {
                if let Some(model) = &settings.model {
                    cli.model = model.clone();
                }
                Box::new(cli) as Box<dyn Model>
            })
        }
    };
    Some(picked)
}

/// Who judges in `judge`'s stead the files it would load as its own: the
/// first agent, installed and signed in with its usual profile, that loads
/// none of its own while it judges.
pub fn stand_in(ground: &Ground) -> Option<Box<dyn Model>> {
    let clean = AgentKind::ALL
        .into_iter()
        .filter(|agent| agent.judging().judge_loads(ground.home).is_empty());
    let mut ready = clean.filter_map(|agent| {
        ready(
            agent,
            agent,
            &agent.agent().usual_profile(ground.home),
            ground,
        )
        .ok()
    });
    ready.next().map(|cli| Box::new(cli) as Box<dyn Model>)
}

fn local(settings: &Settings) -> Result<Box<dyn Model>, String> {
    let url = settings.local_url().map_err(|error| error.to_string())?;
    let Some(model) = settings.model.clone() else {
        return Err("the local judge needs a model: envai config scan-judge-model NAME".into());
    };
    Ok(Box::new(Local { url, model }))
}

/// `agent`'s own command as a judge, where it is installed and signed in:
/// with `profile` where it is the one starting, else with its usual one.
fn ready(
    agent: AgentKind,
    launched: AgentKind,
    profile: &Path,
    ground: &Ground,
) -> Result<Cli, String> {
    let title = agent.agent().title();
    let Some(program) = agent.program(ground.path.clone(), ground.home) else {
        return Err(format!("{title} is not installed"));
    };
    let usual = agent.agent().usual_profile(ground.home);
    let profile = if agent == launched { profile } else { &usual };
    let identity = agent.agent().identity(profile, ground.home, ground.logins);
    if identity.login != Login::Held {
        return Err(format!("{title} is not signed in"));
    }
    Ok(Cli {
        agent,
        program,
        profile: (profile != usual).then(|| profile.to_path_buf()),
        home: ground.home.to_path_buf(),
        model: agent.judging().small_model().to_owned(),
        payer: payer(agent, &identity, profile),
    })
}

/// Whose allowance `profile` spends, the same for every profile signed in
/// to one account: one address signs in to a company's account and to a
/// person's own. Where the account is not known, the profile's own. Made
/// a digest, so that what keeps it holds no address.
fn payer(agent: AgentKind, identity: &Identity, profile: &Path) -> String {
    let mut parts = vec![agent.agent().command().to_owned()];
    match &identity.email {
        Some(email) => {
            parts.push(email.to_lowercase());
            parts.extend(identity.company.clone());
        }
        None => parts.push(profile.to_string_lossy().into_owned()),
    }
    read::sha256(parts.join("\0").as_bytes())[..16].to_owned()
}

#[cfg(test)]
mod tests;
