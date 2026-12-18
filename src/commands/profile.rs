use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use super::app::App;
use super::{AddArgs, config, gh_config, ide, login, outside, update, watch};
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
    let agent = app.profiles()?.named(&name)?.agent;
    let typing = app.make_typing_work();
    println!("{}", report::start(&root, &typing, app.home(), agent));
    let lacking = match agent.agent().is_managed() {
        true => ide::lacking(app),
        false => Vec::new(),
    };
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
        let folders = registry.folders_of_mut(profile.agent);
        match profile.kind {
            Kind::Own => drop(folders.remove(root)),
            _ => drop(folders.insert(root.into(), profile.home.clone())),
        }
        Ok(())
    })?;
    let said = format!(
        "{} {} uses {name}",
        theme::good("✓"),
        tilde(root, app.home())
    );
    Ok(gh_config::with_wrapper_news(app, said))
}

/// An agent envai does not install is started as the person has it.
fn make_ready(app: &App, profile: &Profile, root: &Path) -> Result<()> {
    match profile.nest(root, &app.paths) {
        Some(nest) if profile.agent.agent().is_managed() => update::make_ready(app, &nest),
        _ => Ok(()),
    }
}

pub fn unuse(app: &App, folder: Option<PathBuf>) -> Result<()> {
    let folder = folder.map_or_else(|| app.cwd.clone(), |folder| app.cwd.join(folder));
    let root = folder.canonicalize().unwrap_or(folder);
    println!("{}", unset(app, &root)?);
    Ok(())
}

/// Every agent the folder was told about goes back to what starts around it.
pub fn unset(app: &App, root: &Path) -> Result<String> {
    let was = app.store.update(|registry| {
        let told = AgentKind::ALL
            .into_iter()
            .filter(|agent| registry.folders_of_mut(*agent).remove(root).is_some());
        Ok(told.collect::<Vec<_>>())
    })?;
    let place = tilde(root, app.home());
    if was.is_empty() {
        bail!("{place} was not told to use a profile")
    }
    let registry = app.store.load()?;
    let profiles = app.profiles()?;
    let names: Vec<&str> = was
        .into_iter()
        .map(|agent| {
            let now = registry.place(agent, root, &app.paths);
            now.and_then(|place| profiles.at(&place.profile))
                .or_else(|| usual(&profiles, agent))
                .map_or("the usual one", |profile| &profile.name)
        })
        .collect();
    let names = names.join(" and ");
    let said = format!("{} {place} is back on {names}", theme::good("✓"));
    Ok(gh_config::with_wrapper_news(app, said))
}

fn usual(profiles: &Profiles, agent: AgentKind) -> Option<&Profile> {
    let mut list = profiles.list.iter();
    list.find(|profile| profile.agent == agent && profile.kind == Kind::Usual)
}

pub fn add(app: &App, args: AddArgs) -> Result<()> {
    if !args.agent.agent().is_managed() {
        let agent = args.agent.agent();
        if agent.home_var().is_none() {
            bail!(
                "{} keeps one login for the whole computer, so it has its usual profile alone",
                agent.title()
            )
        }
        if args.base.is_some() {
            bail!("a base is for Claude profiles for now")
        }
        let home = new_home(app, &args.name);
        let record = Record {
            agent: args.agent,
            ..Record::default()
        };
        made(app, &args.name, &home, record)?;
        watch::refresh(app);
        return outside::add(app, args.agent, &args.name, home, args.no_login);
    }
    let nest = create(app, &args.name, args.base.as_deref())?;
    watch::refresh(app);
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
    let home = new_home(app, name);
    let nest = Nest::on_profile(&app.cwd, &home, &app.paths);
    let record = Record {
        config: config::changed(app, &nest, Key::Base, base.unwrap_or("none"))?,
        ..Record::default()
    };
    made(app, name, &home, record)?;
    Ok(nest)
}

/// Where a profile envai makes lives: a folder of its own, never one that
/// was there before.
fn new_home(app: &App, name: &str) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => app.paths.profiles_dir().join(name),
            _ => app.paths.profiles_dir().join(format!("{name}-{n}")),
        })
        .find(|dir| !dir.exists())
        .expect("an unused name exists")
        .join("home")
}

/// Makes the profile's folder and writes it down under its name. The name
/// is checked again while the profiles are held: another envai may have
/// taken it since.
fn made(app: &App, name: &str, home: &Path, record: Record) -> Result<()> {
    app.store.update(|registry| {
        Profiles::names(registry, &app.paths).check_new_name(name)?;
        private_dir(home)?;
        registry.profiles.insert(home.into(), record);
        registry.names.insert(home.into(), name.into());
        Ok(())
    })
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

/// Shows the default of `agent` (Claude's when left out), or makes `name`
/// the default of its own agent; an `agent` that is not its own is refused
/// before anything changes.
pub fn default(app: &App, name: Option<&str>, agent: Option<AgentKind>) -> Result<()> {
    let Some(name) = name else {
        let agent = agent.unwrap_or(AgentKind::Claude);
        let profiles = app.profiles()?;
        let mut list = profiles.list.iter();
        let chosen = list.find(|profile| profile.agent == agent && profile.is_default);
        println!("{}", chosen.map_or("", |profile| &profile.name));
        return Ok(());
    };
    if let Some(agent) = agent {
        refuse_other_agent(app, name, agent)?;
    }
    println!("{}", make_default(app, name)?);
    app.make_typing_work();
    Ok(())
}

fn refuse_other_agent(app: &App, name: &str, agent: AgentKind) -> Result<()> {
    let profiles = app.profiles()?;
    let own = profiles.named(name)?.agent;
    if own != agent {
        bail!(
            "{name} is a {} profile, not {}: nothing was changed. \
             Leave out --agent to make it {}'s default",
            own.agent().title(),
            agent.agent().title(),
            own.agent().title()
        )
    }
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
        *registry.default_of_mut(profile.agent) =
            (profile.kind != Kind::Usual).then(|| profile.home.clone());
        Ok(())
    })?;
    Ok(format!(
        "{} {name} starts wherever no other profile is used",
        theme::good("✓")
    ))
}
