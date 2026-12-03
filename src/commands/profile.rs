use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use super::app::App;
use super::{AddArgs, config, ide, login, update};
use crate::core::agent::AgentKind;
use crate::core::config::Key;
use crate::core::fsutil::{private_dir, tilde};
use crate::core::nest::{Nest, checked_root};
use crate::core::profile::{Kind, Profile, Profiles};
use crate::core::registry::{Record, Registry};
use crate::ui::{report, theme, wizard};

/// `use`: from now on this folder works on that profile.
pub fn choose(app: &App, name: Option<String>, folder: Option<PathBuf>) -> Result<()> {
    let root = checked_root(folder.as_deref().unwrap_or(&app.cwd), &app.paths)?;
    let name = match name {
        Some(name) => name,
        None if std::io::stdin().is_terminal() => {
            wizard::profile(&app.profiles_with_accounts()?.list, &root, app.home())?
        }
        None => bail!("say which profile: envai use <profile>"),
    };
    println!("{}", set(app, &name, &root)?);
    let typing = app.make_typing_work();
    println!("{}", report::start(&root, &typing, app.home()));
    let lacking = ide::lacking(app);
    if !lacking.is_empty() {
        println!("{}", report::ides_lacking(&lacking));
    }
    Ok(())
}

pub fn set(app: &App, name: &str, root: &Path) -> Result<String> {
    let profiles = app.profiles()?;
    let profile = profiles.named(name)?;
    if let Some(own) = profile.own_root().filter(|own| *own != root) {
        bail!(
            "{name} lives inside {} and works only there",
            tilde(own, app.home())
        )
    }
    make_ready(app, profile, root)?;
    app.store.update(|registry| {
        match profile.kind {
            Kind::Own => drop(registry.folders.remove(root)),
            _ => drop(registry.folders.insert(root.into(), profile.home.clone())),
        }
        Ok(())
    })?;
    Ok(format!(
        "{} {} uses {name}",
        theme::good("✓"),
        tilde(root, app.home())
    ))
}

fn make_ready(app: &App, profile: &Profile, root: &Path) -> Result<()> {
    match profile.nest(root, &app.paths) {
        Some(nest) => update::make_ready(app, &nest),
        None => Ok(()),
    }
}

pub fn unuse(app: &App, folder: Option<PathBuf>) -> Result<()> {
    let folder = folder.map_or_else(|| app.cwd.clone(), |folder| app.cwd.join(folder));
    let root = folder.canonicalize().unwrap_or(folder);
    println!("{}", unset(app, &root)?);
    Ok(())
}

pub fn unset(app: &App, root: &Path) -> Result<String> {
    let was = app
        .store
        .update(|registry| Ok(registry.folders.remove(root)))?;
    let place = tilde(root, app.home());
    if was.is_none() {
        bail!("{place} was not told to use a profile")
    }
    let now = app.store.load()?.place(root, &app.paths);
    let profiles = app.profiles()?;
    let name = now
        .and_then(|place| profiles.at(&place.profile))
        .or_else(|| usual(&profiles))
        .map_or("the usual one", |profile| &profile.name);
    Ok(format!("{} {place} is back on {name}", theme::good("✓")))
}

fn usual(profiles: &Profiles) -> Option<&Profile> {
    profiles
        .list
        .iter()
        .find(|profile| profile.kind == Kind::Usual)
}

pub fn add(app: &App, args: AddArgs) -> Result<()> {
    let nest = create(app, &args.name, args.base.as_deref())?;
    update::install(app, &nest, |message| println!("{message}"))?;
    if !args.no_login && std::io::stdin().is_terminal() {
        login::sign_in(app, &nest)?;
    }
    app.make_typing_work();
    println!(
        "Go to a folder and run {}",
        theme::accent(format!("envai use {}", args.name))
    );
    Ok(())
}

/// Nothing is kept of a profile that could not be made as asked.
pub fn create(app: &App, name: &str, base: Option<&str>) -> Result<Nest> {
    app.profiles()?.check_new_name(name)?;
    let home = (1..)
        .map(|n| match n {
            1 => app.paths.profiles_dir().join(name),
            _ => app.paths.profiles_dir().join(format!("{name}-{n}")),
        })
        .find(|dir| !dir.exists())
        .expect("an unused name exists")
        .join("home");
    let nest = Nest::on_profile(&app.cwd, &home, &app.paths);
    let record = Record {
        agent: AgentKind::Claude,
        config: config::changed(app, &nest, Key::Base, base.unwrap_or("none"))?,
        installed: None,
    };
    private_dir(&home)?;
    app.store.update(|registry| {
        registry.profiles.insert(home.clone(), record);
        registry.names.insert(home.clone(), name.into());
        Ok(())
    })?;
    Ok(nest)
}

pub fn alias(app: &App, old: &str, new: &str) -> Result<()> {
    println!("{}", rename(app, old, new)?);
    Ok(())
}

pub fn rename(app: &App, old: &str, new: &str) -> Result<String> {
    app.store.update(|registry: &mut Registry| {
        let profiles = Profiles::names(registry, &app.paths);
        let home = profiles.named(old)?.home.clone();
        profiles.check_new_name(new)?;
        registry.names.insert(home, new.into());
        Ok(())
    })?;
    Ok(format!("{} {old} is called {new} now", theme::good("✓")))
}

pub fn default(app: &App, name: Option<&str>) -> Result<()> {
    let Some(name) = name else {
        let profiles = app.profiles()?;
        let chosen = profiles.list.iter().find(|profile| profile.is_default);
        println!("{}", chosen.map_or("", |profile| &profile.name));
        return Ok(());
    };
    println!("{}", make_default(app, name)?);
    app.make_typing_work();
    Ok(())
}

pub fn make_default(app: &App, name: &str) -> Result<String> {
    let profiles = app.profiles()?;
    let profile = profiles.named(name)?;
    if let Some(own) = profile.own_root() {
        bail!(
            "{name} lives inside {} and works only there",
            tilde(own, app.home())
        )
    }
    make_ready(app, profile, &app.cwd)?;
    app.store.update(|registry| {
        registry.default = (profile.kind != Kind::Usual).then(|| profile.home.clone());
        Ok(())
    })?;
    Ok(format!(
        "{} {name} starts wherever no other profile is used",
        theme::good("✓")
    ))
}
