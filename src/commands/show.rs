use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Error, Result, bail};
use serde_json::json;

use super::app::App;
use super::limits;
use super::live;
use super::upgrade;
use crate::core::account::{self, Account};
use crate::core::agent::AgentKind;
use crate::core::claude;
use crate::core::github::Login as GitHub;
use crate::core::identity::{Identity, Login, SystemLogins};
use crate::core::profile::{Kind, Profile, Profiles};
use crate::core::registry::Why;
use crate::core::release::Version;
use crate::core::shell::{CANNOT_TELL, NONE_HERE};
use crate::ui::limits as limits_ui;
use crate::ui::listing::{self, Reason, Starts};
use crate::ui::report;

pub fn status(app: &App, profile: Option<&str>, json: bool) -> Result<()> {
    if app.wants_usual(profile)? {
        return usual_status(app, json);
    }
    let nest = app.target(profile)?;
    let record = app.record(&nest)?;
    let seen = identity(app, &nest.profile());
    let account = match record.installed {
        None => seen.into(),
        Some(_) => match account::read(&nest, &record, &app.paths) {
            Err(error) if is_forbidden(&error) && seen.login != Login::Absent => seen.into(),
            read => read?.doubted(seen.login),
        },
    };
    let github = GitHub::of(&nest).map(|login| login.user().unwrap_or_default());
    if json {
        let status = json!({
            "root": nest.root(), "profile": nest.profile(), "record": record.without_values(), "account": account,
            "github": github,
        });
        println!("{}", serde_json::to_string_pretty(&status)?);
    } else {
        println!(
            "{}",
            report::status(
                &app.name(&nest)?,
                &nest,
                &record,
                &account,
                github.as_deref(),
                app.home(),
                SystemTime::now(),
            )
        );
        print_limits(app, &nest.profile());
    }
    Ok(())
}

/// The one profile envai does not start still has an owner and a place.
fn usual_status(app: &App, json: bool) -> Result<()> {
    let profile = claude::usual_profile(app.home());
    let account: Account = identity(app, &profile).into();
    if json {
        let status =
            json!({"root": app.cwd, "profile": profile, "record": null, "account": account});
        println!("{}", serde_json::to_string_pretty(&status)?);
    } else {
        let profiles = app.profiles()?;
        let name = profiles.at(&profile).map(|found| found.name.as_str());
        println!(
            "{}",
            report::usual_status(name.unwrap_or_default(), &profile, &account, app.home())
        );
        print_limits(app, &profile);
    }
    Ok(())
}

/// A sandbox lets nothing be prepared for Claude, so it cannot be asked.
fn is_forbidden(error: &Error) -> bool {
    let io = error.chain().filter_map(|cause| cause.downcast_ref());
    io.map(io::Error::kind)
        .any(|kind| kind == ErrorKind::PermissionDenied)
}

/// The windows go under the facts, which are said by then: Claude may take
/// seconds to tell them.
fn print_limits(app: &App, profile: &Path) {
    if let Some(found) = limits::of(app, profile) {
        println!(
            "{}",
            report::row(limits_ui::LABEL, limits_ui::said(&found, SystemTime::now()))
        );
    }
}

fn identity(app: &App, profile: &Path) -> Identity {
    claude::identity(profile, app.home(), &SystemLogins::here(app.home()))
}

pub fn list(app: &App, json: bool) -> Result<()> {
    let profiles = app.profiles_with_accounts()?;
    let live = live::now(&app.paths, &profiles.list);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&listing::json(&profiles.list, &live))?
        );
    } else {
        let starts = every_start(app, &profiles)?;
        let limits = limits::every(app, &profiles.list);
        let list = listing::list(
            &profiles.list,
            &starts,
            &live,
            &limits,
            app.home(),
            line_width(),
        );
        println!("{list}");
        if let Some(newer) = upgrade::known(app) {
            eprintln!("{}", listing::newer(&newer));
        }
    }
    Ok(())
}

/// A pipe has no edge to run into.
fn line_width() -> usize {
    let size = console::Term::stdout().size_checked();
    size.map_or(usize::MAX, |(_, columns)| columns.into())
}

pub fn current(app: &App) -> Result<()> {
    let profiles = app.profiles_with_accounts()?;
    let starts = starts(app, &profiles, AgentKind::Claude)?;
    println!(
        "{}",
        listing::current(&profiles.list, &starts, &app.cwd, app.home())
    );
    Ok(())
}

/// What each agent starts in this folder, Claude's first.
pub fn every_start(app: &App, profiles: &Profiles) -> Result<Vec<Starts>> {
    let every = AgentKind::ALL.map(|agent| starts(app, profiles, agent));
    every.into_iter().collect()
}

/// What `agent` starts in this folder, whoever decided it.
pub fn starts(app: &App, profiles: &Profiles, agent: AgentKind) -> Result<Starts> {
    if let Some(place) = app.place_of(agent)? {
        let reason = match place.why {
            Why::Told => Reason::Told(place.root),
            Why::Own => Reason::Own(place.root),
            Why::Default => Reason::Default,
        };
        return Ok(Starts {
            profile: place.profile,
            reason,
        });
    }
    if let Some(profile) = app.named_by(agent) {
        let found = profiles.at(&profile);
        let said = found.and_then(|found| found.folder_of(&app.cwd));
        let reason = Reason::Terminal(said.map(Into::into));
        return Ok(Starts { profile, reason });
    }
    let usual = profiles
        .list
        .iter()
        .find(|profile| profile.agent == agent && profile.kind == Kind::Usual);
    Ok(Starts {
        profile: usual
            .map(|profile| profile.home.clone())
            .unwrap_or_default(),
        reason: Reason::Default,
    })
}

/// The usual Claude, where it is the Claude that starts in this folder,
/// decided as `envai current` decides it: by this folder, this terminal,
/// else the person's default.
pub fn usual_here(app: &App, profiles: &Profiles) -> Result<Option<Profile>> {
    let home = starts(app, profiles, AgentKind::Claude)?.profile;
    Ok(profiles
        .at(&home)
        .filter(|profile| is_usual_claude(profile))
        .cloned())
}

/// The one Claude envai leaves as it is.
pub fn is_usual_claude(profile: &Profile) -> bool {
    profile.kind == Kind::Usual && profile.agent == AgentKind::Claude
}

pub fn versions(app: &App) -> Result<()> {
    println!("{}", listing::versions(&claudes(app)?));
    Ok(())
}

/// Every Claude on this Mac, with the profiles that use each.
pub fn claudes(app: &App) -> Result<BTreeMap<Version, Vec<String>>> {
    let mut versions: BTreeMap<Version, Vec<String>> = BTreeMap::new();
    for dir in [&app.paths.cache_dir, &app.paths.official_versions()] {
        for version in names_in(dir) {
            versions.entry(version).or_default();
        }
    }
    let claudes = app.profiles()?.list.into_iter();
    for profile in claudes.filter(|profile| profile.agent.is_claude()) {
        let own = profile.record.and_then(|record| record.installed);
        let version = own.map(|installed| installed.version);
        if let Some(version) = version.or_else(|| app.paths.usual_version()) {
            versions.entry(version).or_default().push(profile.name);
        }
    }
    Ok(versions)
}

/// The versions kept in `dir`, one file each.
pub fn names_in(dir: &PathBuf) -> Vec<Version> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut versions: Vec<_> = entries
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect();
    versions.sort();
    versions
}

/// The terminal asks this on every `claude`, so it only reads the registry.
pub fn which(app: &App, quiet: bool, agent: AgentKind) -> Result<()> {
    let root = || match app.place_of(agent)? {
        Some(place) => Ok(Some(place.root)),
        None if app.kept_by_terminal(agent)? => Ok(Some(app.here()?.root().to_path_buf())),
        None => Ok(None),
    };
    match root() {
        Ok(Some(root)) if !quiet => println!("{}", root.display()),
        Ok(Some(_)) => {}
        Ok(None) if quiet => std::process::exit(NONE_HERE),
        Ok(None) => bail!(report::no_override(agent)),
        Err(_) if quiet => std::process::exit(CANNOT_TELL),
        Err(error) => return Err(error),
    }
    Ok(())
}
