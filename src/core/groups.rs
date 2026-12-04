//! Folders that belong together, under a name. A confined session in one of
//! those it may change has them all, and no other session has any of them.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Result, bail};

use super::config::{NestConfig, editable_dir, existing_dir};
use super::folders::{Folders, Right};
use super::text::is_plain_name;

pub type Groups = BTreeMap<String, Folders>;

pub fn checked_name(name: &str) -> Result<&str> {
    if !is_plain_name(name) {
        bail!(
            "a name is up to 24 letters of one alphabet, digits, dots and dashes, and '{name}' \
             is not one"
        )
    }
    Ok(name)
}

/// What was typed, as the folders of a group.
pub fn typed(edit: &[String], read: &[String], home: &Path) -> Result<Folders> {
    let mut folders = Folders::default();
    for raw in read {
        folders.give(&existing_dir(raw, home)?, Some(Right::Read));
    }
    for raw in edit {
        folders.give(&editable_dir(raw, home)?, Some(Right::Edit));
    }
    Ok(folders)
}

/// A group no session is in would give nothing to anybody.
pub fn checked(folders: Folders) -> Result<Folders> {
    if folders.edit.is_empty() {
        bail!("a group needs a folder to edit: it counts for the sessions in one")
    }
    Ok(folders)
}

impl NestConfig {
    /// As it counts for a session in this folder.
    pub fn in_folder(&self, dir: &Path) -> Self {
        let mut folders = Folders::of(self);
        for (_, group) in self.groups_of(dir) {
            folders.add(group);
        }
        let mut config = self.clone();
        folders.put_into(&mut config);
        config
    }

    pub fn groups_of<'a>(&'a self, dir: &'a Path) -> impl Iterator<Item = (&'a str, &'a Folders)> {
        let holds = |group: &Folders| group.edit.iter().any(|given| dir.starts_with(given));
        let groups = self.groups.iter();
        groups
            .filter(move |(_, group)| holds(group))
            .map(|(name, group)| (name.as_str(), group))
    }
}
