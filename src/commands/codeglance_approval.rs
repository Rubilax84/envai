//! codeglance's tools approved in the profiles that have it: from `on`, kept
//! current when an agent starts and after an upgrade (a newer codeglance
//! may have tools an Antigravity profile does not name yet), taken out by
//! `off`. What is written is `core::codeglance::approval`'s; nothing here
//! stops a switch, a start or an upgrade, what went wrong is said.

use std::path::Path;

use super::app::App;
use super::codeglance::{is_on, program};
use crate::core::codeglance::approval;
use crate::core::profile::Profile;

/// What a switch says of the profile's approvals, as a clause of its sentence.
pub fn switch(app: &App, profile: &Profile, program: Option<&Path>, on: bool) -> String {
    match approval::set(profile, program, &app.paths.cache_dir, on) {
        Ok(said) => said,
        Err(error) => format!(". its tools were left as they were: {error:#}"),
    }
}

/// Before an agent starts from the profile at `home`: the approvals as this
/// codeglance needs them, where it has codeglance. One read, and a write
/// only on a change; for an agent that names the tools, one bounded run of
/// codeglance too, unless this codeglance was listed on an earlier start.
pub fn keep_current(app: &App, home: &Path) -> anyhow::Result<()> {
    let profiles = app.profiles()?;
    let Some(profile) = profiles.at(home) else {
        return Ok(());
    };
    renew(app, profile, program(app).as_deref())
}

fn renew(app: &App, profile: &Profile, program: Option<&Path>) -> anyhow::Result<()> {
    if is_on(profile, app.home()) && program.is_some() {
        approval::set(profile, program, &app.paths.cache_dir, true)?;
    }
    Ok(())
}

/// After an upgrade, in every profile that has codeglance.
pub fn renew_all(app: &App) -> String {
    let Some(program) = program(app) else {
        return String::new();
    };
    let profiles = match app.profiles() {
        Ok(profiles) => profiles,
        Err(error) => return format!(". codeglance's tools were not approved again: {error:#}"),
    };
    let failed = profiles.list.iter().filter_map(|profile| {
        let error = renew(app, profile, Some(&program)).err()?;
        Some(format!(
            ". {} keeps its tools as they were: {error:#}",
            profile.name
        ))
    });
    failed.collect()
}
