//! What every command an agent's hook runs, or that puts one in place,
//! needs: the event it is told of, this program's own path, and the profile
//! whose settings it changes.

use std::io::Read;

use anyhow::{Context, Result};
use serde_json::Value;

use super::app::App;
use crate::core::claude;
use crate::core::profile::Profile;

/// The event on stdin; none where it is not one.
pub(super) fn event() -> Option<Value> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).ok()?;
    serde_json::from_str(&input).ok()
}

/// This envai, as a hook names it: not its real name, which an upgrade by
/// a package manager takes away.
pub(super) fn program() -> Result<String> {
    let program = std::env::current_exe()
        .and_then(std::path::absolute)
        .context("cannot tell where this envai is")?;
    Ok(program.to_string_lossy().into_owned())
}

/// The profile `name` names, else the one Claude starts with here.
pub(super) fn profile(app: &App, name: Option<&str>) -> Result<Profile> {
    let profiles = app.profiles()?;
    if let Some(name) = name {
        return Ok(profiles.named(name)?.clone());
    }
    let home = match app.place()? {
        Some(place) => place.profile,
        None => app
            .named_by_terminal()
            .unwrap_or_else(|| claude::usual_profile(app.home())),
    };
    profiles
        .at(&home)
        .cloned()
        .context("nothing starts here: name the profile")
}
