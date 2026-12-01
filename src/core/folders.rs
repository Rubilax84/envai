//! What a confined profile was given besides the folder it starts in.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::config::NestConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Right {
    Read,
    Edit,
}

/// The two lists of a profile, or of a group, as one thing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Folders {
    pub read: Vec<PathBuf>,
    pub edit: Vec<PathBuf>,
}

impl Folders {
    pub fn of(config: &NestConfig) -> Self {
        Self {
            read: config.allow_read.clone(),
            edit: config.allow_edit.clone(),
        }
    }

    pub fn put_into(self, config: &mut NestConfig) {
        config.allow_read = self.read;
        config.allow_edit = self.edit;
    }

    /// What was said of this very folder. On both lists, the wider right holds.
    pub fn given(&self, dir: &Path) -> Option<Right> {
        let on = |list: &[PathBuf]| list.iter().any(|given| given == dir);
        if on(&self.edit) {
            return Some(Right::Edit);
        }
        on(&self.read).then_some(Right::Read)
    }

    /// What it has from the nearest folder above that has any.
    pub fn inherited<'a>(&self, dir: &'a Path) -> Option<(Right, &'a Path)> {
        let mut above = dir.ancestors().skip(1);
        above.find_map(|above| Some((self.given(above)?, above)))
    }

    /// Of two rights to a folder the wider holds.
    pub fn add(&mut self, more: &Folders) {
        for dir in &more.edit {
            self.give(dir, Some(Right::Edit));
        }
        for dir in &more.read {
            if self.given(dir).is_none() {
                self.give(dir, Some(Right::Read));
            }
        }
    }

    pub fn give(&mut self, dir: &Path, right: Option<Right>) {
        self.read.retain(|given| given != dir);
        self.edit.retain(|given| given != dir);
        match right {
            Some(Right::Read) => self.read.push(dir.into()),
            Some(Right::Edit) => self.edit.push(dir.into()),
            None => {}
        }
        self.read.sort();
        self.edit.sort();
    }
}

/// The folders in a folder, by name. Not the links: what they lead to may lie
/// anywhere.
pub fn folders_in(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    let mut folders: Vec<_> = folders.map(|entry| entry.path()).collect();
    folders.sort();
    folders
}
