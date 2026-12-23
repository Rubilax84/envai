//! Whether a plugin stays in place though it holds a danger: where every
//! danger in it is a command shown in its README, a page for people, and
//! nothing known sends an agent there. Decided over what is known of the
//! whole plugin, from every profile that reads it; whatever is not known
//! speaks for moving it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use crate::core::scan::Outside;
use crate::core::scan::readme::{self, Doubt};

/// The rules that found something in each file.
pub type Rules = BTreeMap<PathBuf, BTreeSet<&'static str>>;

/// What is known of a plugin, over all the profiles that read it.
pub struct Plugin<'a> {
    /// Its version's folder, by its real path.
    pub root: &'a Path,
    /// The dangers found anywhere, and what a judge thinks odd.
    pub found: &'a Rules,
    /// What the scans tell of its README; none where they did not look.
    pub doubts: Option<BTreeSet<Doubt>>,
    /// What files outside it say of those in it.
    pub outside: &'a Outside,
    /// Its marketplace gives an agent nothing more of it to read or run.
    pub listed_plainly: bool,
}

/// Why a plugin with a danger stays in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnlyReadme;

impl fmt::Display for OnlyReadme {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(
            "only its README shows a dangerous command, and nothing in the plugin sends an agent there",
        )
    }
}

/// Why it is moved all the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Against {
    /// It is no version of a plugin whose README was looked at.
    NotLookedAt,
    /// A danger, or what a judge thinks odd, is in another file.
    Elsewhere(PathBuf),
    /// The README holds a danger that is no command shown to a person.
    NoCommand(&'static str),
    /// The scans tell that an agent may come to the README, or cannot tell.
    Doubts(BTreeSet<Doubt>),
    /// A file outside the plugin leads into it.
    Outside,
    /// Its marketplace gives more of it, or cannot be read.
    Marketplace,
}

/// Whether `plugin` stays in place, or why not.
pub fn stays(plugin: &Plugin) -> Result<OnlyReadme, Against> {
    let Some(doubts) = &plugin.doubts else {
        return Err(Against::NotLookedAt);
    };
    let found = plugin.found.range(plugin.root.to_path_buf()..);
    let mut inside = found
        .take_while(|(file, _)| file.starts_with(plugin.root))
        .peekable();
    if inside.peek().is_none() {
        return Err(Against::NotLookedAt);
    }
    for (file, rules) in inside {
        if readme::plugin_of(file) != Some(plugin.root) {
            return Err(Against::Elsewhere(file.clone()));
        }
        if let Some(rule) = rules.iter().find(|rule| !readme::is_command(rule)) {
            return Err(Against::NoCommand(rule));
        }
    }
    if !doubts.is_empty() {
        return Err(Against::Doubts(doubts.clone()));
    }
    if *plugin.outside != Outside::default() {
        return Err(Against::Outside);
    }
    match plugin.listed_plainly {
        true => Ok(OnlyReadme),
        false => Err(Against::Marketplace),
    }
}

#[cfg(test)]
mod tests;
