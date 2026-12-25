use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use super::app::App;
use super::ask::a_person;
use super::gh_config;
use crate::core::base;
use crate::core::config::{Key, NestConfig};
use crate::core::folders::Folders;
use crate::core::fsutil::tilde;
use crate::core::isolation;
use crate::core::nest::Nest;
use crate::core::scan::only;
use crate::core::servers;
use crate::ui::report;

const LETS_FILES_OUT: &str = "letting somebody be sent the files that judge keeps from them is \
    for a person at the terminal, an agent cannot do it";

pub fn run(app: &App, nest: Nest, key: Option<String>, value: Option<String>) -> Result<()> {
    let record = app.record(&nest)?;
    match (key, value) {
        (None, _) => {
            println!("{}", report::heading(&app.name(&nest)?, &nest, app.home()));
            println!("{}", report::settings(&record.config, app.home()));
            for (name, folders) in &record.config.groups {
                println!("  group {}", report::group(name, folders, app.home()));
            }
        }
        (Some(key), None) => println!("{}", record.config.get(Key::parse(&key)?, app.home())),
        (Some(key), Some(value)) => {
            let key = Key::parse(&key)?;
            if key == Key::Judge {
                let after = changed(app, &nest, key, &value)?;
                if only::opens(record.config.judge, after.judge) {
                    a_person(LETS_FILES_OUT)?;
                }
            }
            let config = set(app, &nest, key, &value)?;
            println!("{} is {}", key.name(), config.shown(key, app.home()));
            if key == Key::GhConfig {
                gh_config::told(app, &nest, config.gh_config.as_deref())?;
            }
        }
    }
    Ok(())
}

/// Checks the whole configuration before any of it is kept.
pub fn set(app: &App, nest: &Nest, key: Key, value: &str) -> Result<NestConfig> {
    let before = app.record(nest)?.config;
    let after = changed(app, nest, key, value)?;
    if let Some(old) = before
        .base
        .as_ref()
        .filter(|old| after.base.as_ref() != Some(*old))
    {
        base::unlink(nest, old)?;
    }
    if key == Key::GhConfig {
        let (before, after) = (before.gh_config.as_deref(), after.gh_config.as_deref());
        gh_config::carry(nest, before, after)?;
    }
    keep(app, nest, after)
}

/// Both lists at once, for neither says much without the other.
pub fn give(app: &App, nest: &Nest, folders: Folders) -> Result<NestConfig> {
    let mut config = app.record(nest)?.config;
    folders.put_into(&mut config);
    keep(app, nest, config)
}

fn keep(app: &App, nest: &Nest, config: NestConfig) -> Result<NestConfig> {
    if config.allow_edit != app.record(nest)?.config.allow_edit {
        refuse_own_doors(app, nest, &config)?;
    }
    if config.allow_mcp != app.record(nest)?.config.allow_mcp {
        refuse_unknown(app, nest, &config)?;
    }
    let kept = config.clone();
    app.change(nest, |record| {
        record.config = kept;
        Ok(())
    })?;
    Ok(config)
}

fn refuse_unknown(app: &App, nest: &Nest, config: &NestConfig) -> Result<()> {
    let known = servers::known(&nest.profile(), &app.paths);
    let mut named = config.allow_mcp.iter().flatten();
    let Some(unknown) = named.find(|name| !known.contains(*name)) else {
        return Ok(());
    };
    let known: Vec<_> = known.into_iter().collect();
    let has = match known.is_empty() {
        true => "none".into(),
        false => known.join(", "),
    };
    bail!(
        "there is no MCP server {unknown} in this profile, which has {has}. \
         Add one with claude mcp add -s user"
    )
}

/// Asked again at every start: a profile may have come into a folder since it
/// was given.
pub fn refuse_doors(app: &App, nest: &Nest, config: &NestConfig, cwd: &Path) -> Result<()> {
    refuse_own_doors(app, nest, config)?;
    for (group, folders) in config.groups_of(cwd) {
        refuse_group_doors(app, nest, group, folders)?;
    }
    Ok(())
}

fn refuse_own_doors(app: &App, nest: &Nest, config: &NestConfig) -> Result<()> {
    let fix = format!("envai config --profile {} allow-edit", app.name(nest)?);
    refuse(app, &config.allow_edit, &fix)
}

pub fn refuse_group_doors(app: &App, nest: &Nest, group: &str, folders: &Folders) -> Result<()> {
    let fix = format!("envai group --profile {} {group}", app.name(nest)?);
    refuse(app, &folders.edit, &fix)
}

fn refuse(app: &App, edit: &[PathBuf], fix: &str) -> Result<()> {
    let doors = app.doors()?;
    for dir in edit {
        if let Some(door) = doors.in_reach(dir) {
            bail!(
                "with {} to edit, Claude could change {} and let itself out. \
                 Name the folders it works in: {fix}",
                tilde(dir, app.home()),
                tilde(&door, app.home()),
            )
        }
    }
    Ok(())
}

/// What the settings would be, checked and not kept.
pub fn changed(app: &App, nest: &Nest, key: Key, value: &str) -> Result<NestConfig> {
    let mut config = app.record(nest)?.config;
    config.set(key, value, app.home())?;
    if let Some(base) = &config.base {
        isolation::memory_of(base, nest, &config, &app.paths)?;
    }
    Ok(config)
}
