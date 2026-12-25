//! Who judges, as a person set it: an agent named, a local model, or, on
//! `auto`, the agent that starts if it is installed and signed in, else
//! the first other one that is.

use std::ffi::OsString;
use std::path::Path;

use super::allowed::Allowed;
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

/// The judge set, for `launched` starting with `profile`, of those `allowed`
/// to be sent the files: none where it is off, why there is none where it
/// cannot be had or may not be asked.
pub fn judge(
    settings: &Settings,
    allowed: &Allowed,
    launched: AgentKind,
    profile: &Path,
    ground: &Ground,
) -> Option<Result<Box<dyn Model>, String>> {
    if settings.judge == Choice::Off {
        return None;
    }
    if let Some(why) = allowed.clash(settings.judge) {
        return Some(Err(why));
    }
    Some(match allowed {
        Allowed::Anybody => set(settings, launched, profile, ground),
        Allowed::Local => local(settings),
        // With the login of the folder: the usual one may be another person's.
        Allowed::Agent(agent, login) => login
            .clone()
            .and_then(|login| named(settings, *agent, *agent, &login, ground)),
        Allowed::Nobody(why) => Err(why.clone()),
    })
}

/// The one the computer's setting asks, where no profile says anything.
fn set(
    settings: &Settings,
    launched: AgentKind,
    profile: &Path,
    ground: &Ground,
) -> Result<Box<dyn Model>, String> {
    if settings.judge == Choice::Local {
        return local(settings);
    }
    if let Some(agent) = settings.judge.agent() {
        return named(settings, agent, launched, profile, ground);
    }
    let order = std::iter::once(launched).chain(AgentKind::ALL);
    let mut found = order.filter_map(|agent| ready(agent, launched, profile, ground).ok());
    let first = found.next();
    first
        .map(|it| Box::new(it) as Box<dyn Model>)
        .ok_or_else(|| "no judge available".to_owned())
}

/// `agent` as a person named it, with the model they set for it: one set
/// beside `auto` is of no agent, and this one may not have it.
fn named(
    settings: &Settings,
    agent: AgentKind,
    launched: AgentKind,
    profile: &Path,
    ground: &Ground,
) -> Result<Box<dyn Model>, String> {
    let mut cli = ready(agent, launched, profile, ground)?;
    if let Some(model) = settings
        .model
        .as_ref()
        .filter(|_| settings.judge != Choice::Auto)
    {
        cli.model = model.clone();
    }
    Ok(Box::new(cli))
}

/// Who judges in `judge`'s stead the files it would load as its own: the
/// first agent, installed and signed in with its usual profile, that loads
/// none of its own while it judges. None where only one is `allowed`.
pub fn stand_in(allowed: &Allowed, ground: &Ground) -> Option<Box<dyn Model>> {
    if !allowed.takes_a_stand_in() {
        return None;
    }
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
