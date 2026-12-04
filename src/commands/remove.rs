use std::io::IsTerminal;

use anyhow::{Result, bail};

use super::app::App;
use super::{login, outside};
use crate::core::agent::AgentKind;
use crate::core::fsutil::tilde;
use crate::core::nest::Nest;

pub fn run(app: &App, profile: Option<&str>, yes: bool) -> Result<()> {
    let nest = &match app.unmanaged(profile)? {
        Some(other) => Nest::on_profile(&app.cwd, &other.home, &app.paths),
        None => app.told(profile)?,
    };
    refuse_if_not_ours(app, nest)?;
    if nest.is_shared() && profile.is_none() {
        bail!("other folders may use this profile too. Say its name: envai rm <profile>")
    }
    if !yes {
        if !std::io::stdin().is_terminal() {
            bail!("remove asks before it acts; pass --yes to skip the question")
        }
        let what = match nest.is_shared() {
            true => app
                .profiles()?
                .at(&nest.profile())
                .map(|profile| profile.name.clone()),
            false => Some(format!("Claude of {}", tilde(nest.root(), app.home()))),
        };
        let question = format!(
            "Sign out and move {} to the Trash?",
            what.unwrap_or_default()
        );
        if !cliclack::confirm(question)
            .initial_value(false)
            .interact()?
        {
            println!("Nothing was changed");
            return Ok(());
        }
    }
    println!("{}", remove(app, nest)?);
    Ok(())
}

/// Signs out first, while the profile is where the Keychain knows it: after
/// the move nothing could delete that entry.
pub fn remove(app: &App, nest: &Nest) -> Result<String> {
    refuse_if_not_ours(app, nest)?;
    let profiles = app.profiles()?;
    let found = profiles.at(&nest.profile());
    let kind = found.map_or(AgentKind::Claude, |profile| profile.agent);
    let agent = kind.agent();
    let nobody_ran_it = nest.is_shared() && app.record(nest)?.installed.is_none();
    let signed_out = match agent.is_managed() {
        false => outside::sign_out(app, kind, &nest.profile()),
        true if nobody_ran_it => Ok(()),
        true => login::sign_out(app, nest),
    };
    let trashed = nest.move_to_trash(app.home())?;
    app.store.update(|registry| {
        registry.forget(&nest.profile());
        Ok(())
    })?;
    let place = match trashed {
        Some(path) => format!("It is in the Trash: {}", tilde(&path, app.home())),
        None => "It was already gone".into(),
    };
    Ok(match signed_out {
        Ok(()) => place,
        Err(error) => format!(
            "{place}\nIt could not sign out ({error}). Its login may still be in Keychain Access \
             under {}",
            agent.keychain_name()
        ),
    })
}

fn refuse_if_not_ours(app: &App, nest: &Nest) -> Result<()> {
    if nest.is_shared() && !nest.profile().starts_with(app.paths.profiles_dir()) {
        bail!(
            "{} was not made by envai, so envai does not delete it. envai logout signs out of it",
            tilde(&nest.profile(), app.home())
        )
    }
    Ok(())
}
