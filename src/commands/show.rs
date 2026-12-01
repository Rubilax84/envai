use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::Result;
use serde_json::json;

use super::app::App;
use crate::core::profile::{Kind, Profiles};
use crate::core::registry::Why;
use crate::core::release::Version;
use crate::core::shell::{CANNOT_TELL, NONE_HERE};
use crate::core::{account, claude};
use crate::ui::listing::{self, Reason, Starts};
use crate::ui::report;

pub fn status(app: &App, profile: Option<&str>, json: bool) -> Result<()> {
    let nest = app.target(profile)?;
    let record = app.record(&nest)?;
    let account = match record.installed {
        Some(_) => account::read(&nest, &record, &app.paths)?,
        None => claude::identity(&nest.profile(), app.home(), &claude::Keychain).into(),
    };
    if json {
        let status = json!({
            "root": nest.root(), "profile": nest.profile(), "record": record.without_values(), "account": account,
        });
        println!("{}", serde_json::to_string_pretty(&status)?);
    } else {
        println!(
            "{}",
            report::status(&app.name(&nest)?, &nest, &record, &account, app.home())
        );
    }
    Ok(())
}

pub fn list(app: &App, json: bool) -> Result<()> {
    let profiles = app.profiles_with_accounts()?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&listing::json(&profiles.list))?
        );
    } else {
        let starts = starts(app, &profiles)?;
        println!(
            "{}",
            listing::list(&profiles.list, &starts, app.home(), line_width())
        );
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
    let starts = starts(app, &profiles)?;
    println!(
        "{}",
        listing::current(&profiles.list, &starts, &app.cwd, app.home())
    );
    Ok(())
}

/// What `claude` starts in this folder, whoever decided it.
pub fn starts(app: &App, profiles: &Profiles) -> Result<Starts> {
    if let Some(place) = app.place()? {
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
    if let Some(profile) = app.named_by_terminal() {
        let folders = profiles.at(&profile).map(|found| &found.folders);
        let said = app
            .cwd
            .ancestors()
            .find(|dir| folders.is_some_and(|f| f.contains_key(*dir)));
        let reason = Reason::Terminal(said.map(Into::into));
        return Ok(Starts { profile, reason });
    }
    let usual = profiles
        .list
        .iter()
        .find(|profile| profile.kind == Kind::Usual);
    Ok(Starts {
        profile: usual
            .map(|profile| profile.home.clone())
            .unwrap_or_default(),
        reason: Reason::Default,
    })
}

pub fn versions(app: &App) -> Result<()> {
    let mut versions: BTreeMap<Version, Vec<String>> = BTreeMap::new();
    for dir in [&app.paths.cache_dir, &app.paths.official_versions()] {
        for version in names_in(dir) {
            versions.entry(version).or_default();
        }
    }
    for profile in app.profiles()?.list {
        let own = profile.record.and_then(|record| record.installed);
        let version = own.map(|installed| installed.version);
        if let Some(version) = version.or_else(|| app.paths.usual_version()) {
            versions.entry(version).or_default().push(profile.name);
        }
    }
    println!("{}", listing::versions(&versions));
    Ok(())
}

fn names_in(dir: &PathBuf) -> Vec<Version> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect()
}

/// The terminal asks this on every `claude`, so it only reads the registry.
pub fn which(app: &App, quiet: bool) -> Result<()> {
    match app.place() {
        Ok(Some(place)) if !quiet => println!("{}", place.root.display()),
        Ok(Some(_)) => {}
        Ok(None) if quiet => std::process::exit(NONE_HERE),
        Ok(None) => drop(app.here()?),
        Err(_) if quiet => std::process::exit(CANNOT_TELL),
        Err(error) => return Err(error),
    }
    Ok(())
}
