//! The names of what a person has already, for the places of a line that take
//! one: profiles, groups, programs, rooms, copies and what the watch moved.

use super::Offer;
use crate::commands::app::App;
use crate::commands::{room, show};
use crate::core::copies::Copies;
use crate::core::fsutil::tilde;
use crate::core::program::{CLAUDE, NAMES as PROGRAM_NAMES};
use crate::core::room::recent::newest_first;
use crate::core::watch::quarantine;
use crate::ui::report;

/// The programs there are to take away, Claude by each version envai keeps.
pub(super) fn installed(app: &App) -> Offer {
    let kept = show::names_in(&app.paths.cache_dir).into_iter();
    let claudes = kept.map(|version| (format!("{CLAUDE}@{version}"), String::new()));
    let tools = PROGRAM_NAMES.iter().filter(|name| **name != CLAUDE);
    claudes
        .chain(tools.map(|name| (name.to_string(), String::new())))
        .collect()
}

pub(super) fn profiles(app: &App) -> Offer {
    let found = app.profiles().map(|found| found.list).unwrap_or_default();
    let home = app.home();
    found
        .into_iter()
        .map(|profile| (profile.name, tilde(&profile.home, home)))
        .collect()
}

pub(super) fn groups(app: &App, profile: Option<&str>) -> Offer {
    let nest = app.target(profile);
    let record = nest.and_then(|nest| app.record(&nest));
    let groups = record.map(|record| record.config.groups);
    let groups = groups.unwrap_or_default();
    let about = |folders| report::group_folders(folders, app.home());
    groups
        .iter()
        .map(|(name, folders)| (name.clone(), about(folders)))
        .collect()
}

pub(super) fn rooms(app: &App) -> Offer {
    bare(newest_first(&room::rooms_of(&app.paths)).unwrap_or_default())
}

pub(super) fn copies(app: &App) -> Offer {
    let listed = Copies::of(&app.paths, std::env::vars_os()).list();
    let copies = listed.map(|listed| listed.copies).unwrap_or_default();
    bare(copies.into_iter().map(|copy| copy.name))
}

pub(super) fn moved(app: &App) -> Offer {
    let moved = quarantine::list(&app.paths.config_dir).into_iter();
    bare(moved.map(|(id, _)| id))
}

fn bare(names: impl IntoIterator<Item = String>) -> Offer {
    let names = names.into_iter();
    names.map(|name| (name, String::new())).collect()
}
