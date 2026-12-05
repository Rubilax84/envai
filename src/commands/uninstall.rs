//! `envai uninstall`: a Claude version from envai's store, or a program by
//! whatever put it on this Mac.

use anyhow::{Result, bail};

use super::app::App;
use super::{ask, codeglance, show};
use crate::core::fsutil::tilde;
use crate::core::os::THIS_COMPUTER;
use crate::core::program::{Program, Tool};
use crate::core::release::{Channel, Version};
use crate::core::removal::Removal;

const NOTHING: &str = "Nothing was changed";

pub fn run(app: &App, program: &str, yes: bool) -> Result<()> {
    match program.parse()? {
        Program::Claude(Some(Channel::Pinned(version))) => claude(app, &version, yes),
        Program::Claude(Some(line)) => {
            bail!("name the version itself, not {line}: envai versions lists them")
        }
        Program::Claude(None) => {
            bail!("name the version: envai uninstall claude@<version>. envai versions lists them")
        }
        Program::Tool(tool) => self::tool(app, tool, yes),
    }
}

/// Only what envai keeps: the usual Claude's own versions are its own.
fn claude(app: &App, version: &Version, yes: bool) -> Result<()> {
    let users = show::claudes(app)?.remove(version).unwrap_or_default();
    if !users.is_empty() {
        bail!(
            "{} use Claude {version}. Move them to another first: envai update <profile> --to \
             <version>",
            users.join(", ")
        )
    }
    let kept = app.paths.cache_dir.join(version.to_string());
    if !kept.is_file() {
        match app
            .paths
            .official_versions()
            .join(version.to_string())
            .exists()
        {
            true => bail!("Claude {version} is your usual Claude's own: envai leaves it"),
            false => bail!("envai keeps no Claude {version}. envai versions lists them"),
        }
    }
    if !yes
        && !ask::confirmed(
            "uninstall",
            &format!("Delete Claude {version} from envai's store?"),
        )?
    {
        println!("{NOTHING}");
        return Ok(());
    }
    app.installer()?.forget(version);
    if kept.exists() {
        bail!(
            "Claude {version} could not be deleted: {}",
            tilde(&kept, app.home())
        )
    }
    println!("Claude {version} is gone from envai's store");
    Ok(())
}

/// The first copy, the one that runs; codeglance only once no agent starts
/// it, which would otherwise fail on every start.
fn tool(app: &App, tool: Tool, yes: bool) -> Result<()> {
    let path = std::env::var_os("PATH");
    let home = app.home();
    let title = tool.title();
    let Some(found) = tool.found(path.clone(), home) else {
        bail!("{title} is not on {THIS_COMPUTER}")
    };
    if tool == Tool::Codeglance {
        refuse_while_on(app)?;
    }
    let removal = Removal::of(&found, home);
    let question = format!("Take {title} away: {}?", removal.line());
    if !yes && !ask::confirmed("uninstall", &question)? {
        println!("{NOTHING}");
        return Ok(());
    }
    removal.run(path.clone(), home, &app.paths.places.trash)?;
    match tool.found(path, home) {
        Some(other) if other != found => {
            println!(
                "{title} is gone; another copy is still here: {}",
                tilde(&other, home)
            )
        }
        Some(_) => bail!("{title} is still here: {}", tilde(&found, home)),
        None => println!("{title} is gone"),
    }
    Ok(())
}

fn refuse_while_on(app: &App) -> Result<()> {
    let profiles = app.profiles()?.list;
    let on: Vec<String> = profiles
        .into_iter()
        .filter(|profile| codeglance::is_on(profile, app.home()))
        .map(|profile| profile.name)
        .collect();
    if !on.is_empty() {
        bail!(
            "the agents of {} start codeglance. Turn it off there first: envai codeglance off \
             <profile>",
            on.join(", ")
        )
    }
    Ok(())
}
