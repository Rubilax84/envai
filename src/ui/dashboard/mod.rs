//! What the dashboard holds and what a key does to it. `view` draws it.

mod view;

use std::path::{Path, PathBuf};

use ratatui::crossterm::event::KeyCode;

use crate::core::account::Account;
use crate::core::fsutil::tilde;
use crate::core::registry::Record;

#[derive(Debug, Clone)]
pub struct Folder {
    pub root: PathBuf,
    pub record: Record,
    /// `None` until the folder's Claude has answered.
    pub account: Option<Account>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    EditBase(String),
    ConfirmRemove,
}

/// What the person asked for; the command carries it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Open(PathBuf),
    SignIn(PathBuf),
    SignOut(PathBuf),
    Update(PathBuf),
    Confine(PathBuf, bool),
    Base(PathBuf, String),
    Doctor(PathBuf),
    Remove(PathBuf),
    Add,
}

pub struct Dashboard {
    pub folders: Vec<Folder>,
    pub selected: usize,
    pub mode: Mode,
    pub message: Option<Result<String, String>>,
    pub(super) home: PathBuf,
}

impl Dashboard {
    pub fn new(folders: Vec<Folder>, current: Option<&Path>, home: &Path) -> Self {
        let selected = folders
            .iter()
            .position(|f| Some(f.root.as_path()) == current)
            .unwrap_or(0);
        Self {
            folders,
            selected,
            mode: Mode::Browse,
            message: None,
            home: home.to_path_buf(),
        }
    }

    pub fn set_account(&mut self, root: &Path, account: Account) {
        if let Some(folder) = self.folders.iter_mut().find(|folder| folder.root == root) {
            folder.account = Some(account);
        }
    }

    /// Keeps the place in the list across a reload, and the accounts already
    /// known.
    pub fn reload(&mut self, mut folders: Vec<Folder>) {
        for folder in &mut folders {
            let known = self.folders.iter().find(|old| old.root == folder.root);
            folder.account = known.and_then(|old| old.account.clone());
        }
        self.folders = folders;
        self.selected = self.selected.min(self.folders.len().saturating_sub(1));
    }

    pub fn press(&mut self, key: KeyCode) -> Option<Action> {
        match std::mem::replace(&mut self.mode, Mode::Browse) {
            Mode::Browse => self.browse(key),
            Mode::EditBase(text) => self.edit_base(key, text),
            Mode::ConfirmRemove => self.confirm_remove(key),
        }
    }

    pub(super) fn current(&self) -> Option<&Folder> {
        self.folders.get(self.selected)
    }

    fn browse(&mut self, key: KeyCode) -> Option<Action> {
        self.message = None;
        match key {
            KeyCode::Char('q') | KeyCode::Esc => return Some(Action::Quit),
            KeyCode::Char('n') => return Some(Action::Add),
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.folders.len().saturating_sub(1));
            }
            _ => return self.on_folder(key),
        }
        None
    }

    fn on_folder(&mut self, key: KeyCode) -> Option<Action> {
        let folder = self.current()?;
        let root = folder.root.clone();
        match key {
            KeyCode::Enter => Some(Action::Open(root)),
            KeyCode::Char('l') => match &folder.account {
                Some(account) if account.logged_in => Some(Action::SignOut(root)),
                Some(_) => Some(Action::SignIn(root)),
                None => None,
            },
            KeyCode::Char('u') => Some(Action::Update(root)),
            KeyCode::Char('c') => Some(Action::Confine(root, !folder.record.config.confine)),
            KeyCode::Char('d') => Some(Action::Doctor(root)),
            KeyCode::Char('b') => {
                let base = folder
                    .record
                    .config
                    .base
                    .as_ref()
                    .map(|path| tilde(path, &self.home));
                self.mode = Mode::EditBase(base.unwrap_or_default());
                None
            }
            KeyCode::Char('x') => {
                self.mode = Mode::ConfirmRemove;
                None
            }
            _ => None,
        }
    }

    fn edit_base(&mut self, key: KeyCode, mut text: String) -> Option<Action> {
        match key {
            KeyCode::Esc => return None,
            KeyCode::Enter => return self.current().map(|f| Action::Base(f.root.clone(), text)),
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) => text.push(c),
            _ => {}
        }
        self.mode = Mode::EditBase(text);
        None
    }

    fn confirm_remove(&mut self, key: KeyCode) -> Option<Action> {
        match key {
            KeyCode::Char('y') => self
                .current()
                .map(|folder| Action::Remove(folder.root.clone())),
            _ => None,
        }
    }
}
