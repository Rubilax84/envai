//! The folders a profile may use besides its own: a walk through the disk
//! where each can be given or taken. `picker_view` draws it.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use ratatui::crossterm::event::KeyCode;

use crate::core::confine::can_hold;
use crate::core::folders::{Folders, Right, folders_in};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    pub folders: Folders,
    /// The folder that is looked into. It is the first of the rows itself.
    pub(super) dir: PathBuf,
    pub(super) rows: Vec<PathBuf>,
    pub(super) selected: usize,
    home: PathBuf,
    /// Whose they are, when not the profile's own.
    pub(super) group: Option<String>,
}

/// What a key came to.
pub(super) enum Picked {
    Going(Picker),
    Kept(Picker),
    Dropped,
}

impl Picker {
    /// Opens where the folders are that were given before, or else beside the
    /// one the person is in.
    pub fn new(folders: Folders, here: &Path, home: &Path) -> Self {
        let known = folders.edit.iter().chain(&folders.read).next();
        let beside = known.map(PathBuf::as_path).unwrap_or(here);
        let dir = match beside.parent() {
            Some(parent) if beside != home => parent.to_path_buf(),
            _ => beside.to_path_buf(),
        };
        let mut picker = Self {
            folders,
            dir: PathBuf::new(),
            rows: Vec::new(),
            selected: 0,
            home: home.to_path_buf(),
            group: None,
        };
        picker.look_into(dir, here);
        picker
    }

    pub(super) fn of_group(self, name: &str) -> Self {
        Self {
            group: Some(name.into()),
            ..self
        }
    }

    pub(super) fn press(mut self, key: KeyCode) -> Picked {
        match key {
            KeyCode::Esc | KeyCode::Char('q') => return Picked::Dropped,
            KeyCode::Enter => return Picked::Kept(self),
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.rows.len() - 1);
            }
            KeyCode::Right | KeyCode::Char('l') => {
                let inside = self.rows[self.selected].clone();
                self.look_into(inside.clone(), &inside);
            }
            KeyCode::Left | KeyCode::Char('h') => self.go_up(),
            KeyCode::Char(' ') => self.change(),
            _ => {}
        }
        Picked::Going(self)
    }

    /// Hidden folders are many and seldom meant: only those already given.
    fn look_into(&mut self, dir: PathBuf, select: &Path) {
        let shown = folders_in(&dir)
            .into_iter()
            .filter(|folder| !is_hidden(folder) || self.folders.given(folder).is_some());
        self.rows = std::iter::once(dir.clone()).chain(shown).collect();
        let found = self.rows.iter().position(|row| row == select);
        self.selected = found.unwrap_or(0);
        self.dir = dir;
    }

    fn go_up(&mut self) {
        let left = self.dir.clone();
        if let Some(above) = left.parent() {
            self.look_into(above.to_path_buf(), &left);
        }
    }

    /// Nothing, to edit, to read, and around again.
    fn change(&mut self) {
        let folder = self.rows[self.selected].clone();
        let next = match self.folders.given(&folder) {
            None if can_hold(&folder, &self.home) => Some(Right::Edit),
            None | Some(Right::Edit) => Some(Right::Read),
            Some(Right::Read) => None,
        };
        self.folders.give(&folder, next);
    }
}

fn is_hidden(folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or(OsStr::new(""));
    name.as_encoded_bytes().starts_with(b".")
}
