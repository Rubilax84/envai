use anyhow::{Result, bail};

use super::GroupArgs;
use super::app::App;
use super::config::refuse_group_doors;
use crate::core::folders::Folders;
use crate::core::groups::{checked, checked_name, typed};
use crate::core::nest::Nest;
use crate::ui::report;

pub fn run(app: &App, args: GroupArgs) -> Result<()> {
    let nest = app.target(args.profile.as_deref())?;
    let Some(name) = &args.group else {
        return show(app, &nest);
    };
    if args.remove {
        println!("{}", remove(app, &nest, name)?);
        return Ok(());
    }
    if args.folders.is_empty() && args.read.is_empty() {
        let groups = app.record(&nest)?.config.groups;
        let Some(folders) = groups.get(name) else {
            bail!("there is no group '{name}'. Make it: envai group {name} <folders>")
        };
        println!("{}", report::group(name, folders, app.home()));
        return Ok(());
    }
    let folders = typed(&args.folders, &args.read, app.home())?;
    println!("{}", set(app, &nest, name, folders)?);
    Ok(())
}

fn show(app: &App, nest: &Nest) -> Result<()> {
    let groups = app.record(nest)?.config.groups;
    if groups.is_empty() {
        println!("No groups yet. Make one: envai group <name> <folders>");
    }
    for (name, folders) in &groups {
        println!("{}", report::group(name, folders, app.home()));
    }
    Ok(())
}

/// Makes it, or gives one that is there other folders.
pub fn set(app: &App, nest: &Nest, name: &str, folders: Folders) -> Result<String> {
    let name = checked_name(name)?;
    let folders = checked(folders)?;
    refuse_group_doors(app, nest, name, &folders)?;
    let said = report::group(name, &folders, app.home());
    app.change(nest, |record| {
        record.config.groups.insert(name.into(), folders);
        Ok(())
    })?;
    Ok(match app.record(nest)?.config.holds_commands() {
        true => said,
        false => format!("{said}\nIt counts once confine is on"),
    })
}

pub fn remove(app: &App, nest: &Nest, name: &str) -> Result<String> {
    app.change(nest, |record| match record.config.groups.remove(name) {
        Some(_) => Ok(()),
        None => bail!("there is no group '{name}'"),
    })?;
    Ok(format!("The group {name} is gone, its folders stay"))
}
