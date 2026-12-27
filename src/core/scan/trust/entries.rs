//! What the marketplace gave an agent of a plugin when a file of it was
//! trusted: a person said yes to the file as it was used then, and an entry
//! can have it used anew with not a byte of the plugin changed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::super::marketplace::{Entry, Lists};
use super::super::store;
use super::super::ties::Uses;
use super::{path_key, plugin_of};

const FILE: &str = "trusted-entries.json";

/// The SHA-256 of what each entry gave, by the key of the file trusted.
type Kept = BTreeMap<String, BTreeSet<String>>;

#[derive(Debug, Default)]
pub struct Entries(Kept);

/// What marketplaces gave of the plugins some files are in, taken before a
/// person is asked of those: what came after was never shown.
#[derive(Debug, Default)]
pub struct Gave(Kept);

impl Gave {
    /// As it is now, for each of `files`.
    pub fn now<'a>(files: impl IntoIterator<Item = &'a Path>) -> Self {
        let mut lists = Lists::default();
        let gave = files.into_iter().filter_map(|file| {
            let root = plugin_of(file)?;
            let plugins = root.ancestors().nth(4)?;
            let entries = lists.entries_of(plugins, &root).into_iter().flatten();
            let given = entries.filter_map(|entry: Entry| entry.given_sha256());
            Some((path_key(file).into_owned(), given.collect()))
        });
        Self(gave.collect())
    }

    /// As a scan met it, by how that found each of `files` used.
    pub fn shown(files: &[(PathBuf, String)], uses: &BTreeMap<PathBuf, Uses>) -> Self {
        let in_plugins = files.iter().filter(|(file, _)| plugin_of(file).is_some());
        let gave = in_plugins.map(|(file, _)| {
            let given = uses.get(file).map(|uses| uses.given.clone());
            (path_key(file).into_owned(), given.unwrap_or_default())
        });
        Self(gave.collect())
    }
}

impl Entries {
    pub fn load(config_dir: &Path) -> Self {
        Self(store::load(config_dir, FILE))
    }

    /// Keeps what was given as files were trusted. The store of what is
    /// trusted is held by the caller.
    pub fn keep(config_dir: &Path, gave: Gave) -> Result<()> {
        if gave.0.is_empty() {
            return Ok(());
        }
        let mut kept = Self::load(config_dir);
        kept.0.extend(gave.0);
        store::save(config_dir, FILE, &kept.0)
    }

    /// What was given as `file` was trusted; none where that is not known,
    /// as of all that was trusted before it was kept.
    pub fn then(&self, file: &Path) -> Option<&BTreeSet<String>> {
        self.0.get(path_key(file).as_ref())
    }
}
