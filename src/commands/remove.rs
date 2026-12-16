use std::path::Path;

use anyhow::{Result, bail};

use super::app::App;
use super::{ask, login, outside};
use crate::core::agent::AgentKind;
use crate::core::fsutil::tilde;
use crate::core::identity::store_name;
use crate::core::nest::Nest;
use crate::core::profile::{Kind, Profile};

pub fn run(app: &App, profile: Option<&str>, yes: bool) -> Result<()> {
    let nest = &match app.unmanaged(profile)? {
        Some(other) => Nest::on_profile(&app.cwd, &other.home, &app.paths),
        None => app.told(profile)?,
    };
    let profiles = app.profiles()?;
    let found = profiles.at(&nest.profile());
    refuse_if_unremovable(app, nest, found)?;
    if nest.is_shared() && profile.is_none() {
        bail!("other folders may use this profile too. Say its name: envai rm <profile>")
    }
    if !yes {
        let question = confirm_question(app.home(), nest, found);
        if !ask::confirmed("remove", &question)? {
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
    let profiles = app.profiles()?;
    let found = profiles.at(&nest.profile());
    refuse_if_unremovable(app, nest, found)?;
    let kind = found.map_or(AgentKind::Claude, |profile| profile.agent);
    let agent = kind.agent();
    let nobody_ran_it = nest.is_shared() && app.record(nest)?.installed.is_none();
    let signed_out = match agent.is_managed() {
        false => outside::sign_out(app, kind, &nest.profile()),
        true if nobody_ran_it => Ok(()),
        true => login::sign_out(app, nest),
    };
    let trashed = nest.move_to_trash(&app.paths.places.trash)?;
    app.store.update(|registry| {
        registry.forget(&nest.profile());
        Ok(())
    })?;
    let place = match trashed {
        Some(path) => format!("It is in the Trash: {}", tilde(&path, app.home())),
        None => "It was already gone".into(),
    };
    let said = match signed_out {
        Ok(()) => place,
        Err(error) => format!(
            "{place}\nIt could not sign out ({error}). Its login may still be in {} under {}",
            store_name(app.paths.places.os),
            agent.keychain_name()
        ),
    };
    Ok(super::gh_config::with_wrapper_news(app, said))
}

fn confirm_question(home: &Path, nest: &Nest, profile: Option<&Profile>) -> String {
    if profile.is_some_and(|profile| profile.kind == Kind::Found) {
        return format!(
            "envai did not make {}. Sign out and move it to the Trash?",
            tilde(&nest.profile(), home)
        );
    }
    let what = match nest.is_shared() {
        true => profile.map(|profile| profile.name.clone()),
        false => Some(format!("Claude of {}", tilde(nest.root(), home))),
    };
    format!(
        "Sign out and move {} to the Trash?",
        what.unwrap_or_default()
    )
}

fn refuse_if_unremovable(app: &App, nest: &Nest, profile: Option<&Profile>) -> Result<()> {
    let refused = match profile {
        Some(profile) if !profile.kind.can_be_removed() => Some(profile.agent),
        Some(_) => None,
        None => AgentKind::ALL
            .into_iter()
            .find(|kind| kind.agent().usual_profile(app.home()) == nest.profile()),
    };
    if let Some(kind) = refused {
        let agent = kind.agent();
        bail!(
            "this is your usual {}. envai leaves it as it is: use {} itself",
            agent.title(),
            agent.command()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use super::*;
    use crate::core::identity::Identity;
    use crate::core::paths::Paths;

    fn sample(name: &str, kind: Kind, home: PathBuf) -> Profile {
        Profile {
            agent: AgentKind::Claude,
            name: name.into(),
            kind,
            home,
            identity: Identity::default(),
            record: None,
            folders: BTreeMap::new(),
            is_default: false,
        }
    }

    #[test]
    fn confirm_question_names_folder_only_for_found_profiles() {
        let home = Path::new("/Users/x");
        let paths = Paths::new(home, None);

        let found_dir = home.join(".claude-personal");
        let found_nest = Nest::on_profile(home, &found_dir, &paths);
        let found = sample("personal", Kind::Found, found_dir);
        assert_eq!(
            confirm_question(home, &found_nest, Some(&found)),
            "envai did not make ~/.claude-personal. Sign out and move it to the Trash?"
        );

        let made_dir = paths.profiles_dir().join("client/home");
        let made_nest = Nest::on_profile(home, &made_dir, &paths);
        let made = sample("client", Kind::Made, made_dir);
        assert_eq!(
            confirm_question(home, &made_nest, Some(&made)),
            "Sign out and move client to the Trash?"
        );

        let own_nest = Nest::at(&home.join("work/app"));
        let own = sample("app", Kind::Own, own_nest.profile());
        assert_eq!(
            confirm_question(home, &own_nest, Some(&own)),
            "Sign out and move Claude of ~/work/app to the Trash?"
        );
    }

    #[test]
    fn every_kind_except_usual_can_be_removed() {
        assert!(!Kind::Usual.can_be_removed());
        assert!(Kind::Found.can_be_removed());
        assert!(Kind::Made.can_be_removed());
        assert!(Kind::Own.can_be_removed());
    }
}
