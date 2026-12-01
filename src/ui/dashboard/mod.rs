//! What the dashboard holds and what a key does to it. `view` draws it.

mod view;

use std::path::{Path, PathBuf};

use ratatui::crossterm::event::KeyCode;

use crate::core::fsutil::tilde;
use crate::core::profile::{Kind, Link, Profile};
use crate::ui::listing::Starts;

/// What the person is typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    NewProfile,
    Base,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Type(Field, String),
    ConfirmRemove,
}

/// What the person asked for; the command carries it out. A profile is
/// called by where it lives, which no rename changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Open(PathBuf),
    Use(PathBuf),
    Unuse,
    SignIn(PathBuf),
    SignOut(PathBuf),
    Rename(PathBuf, String),
    Default(PathBuf),
    Update(PathBuf),
    Confine(PathBuf, bool),
    Base(PathBuf, String),
    Doctor(PathBuf),
    Remove(PathBuf),
    Add(String),
    /// A login of its own for the folder the person is in.
    Own,
}

/// Where the person is, and what would start there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Here {
    pub dir: PathBuf,
    pub starts: Starts,
}

pub struct Dashboard {
    pub profiles: Vec<Profile>,
    pub selected: usize,
    pub mode: Mode,
    pub message: Option<Result<String, String>>,
    pub here: Here,
    pub(super) home: PathBuf,
}

impl Dashboard {
    pub fn new(profiles: Vec<Profile>, here: Here, home: &Path) -> Self {
        let starts = &here.starts.profile;
        let selected = profiles.iter().position(|p| p.home == *starts).unwrap_or(0);
        Self {
            profiles,
            selected,
            mode: Mode::Browse,
            message: None,
            here,
            home: home.to_path_buf(),
        }
    }

    /// Stays on the same profile, wherever it is in the list now.
    pub fn reload(&mut self, profiles: Vec<Profile>, here: Here) {
        let was = self.current().map(|profile| profile.home.clone());
        let found = profiles.iter().position(|p| Some(&p.home) == was.as_ref());
        self.selected = found.unwrap_or(self.selected.min(profiles.len().saturating_sub(1)));
        self.profiles = profiles;
        self.here = here;
    }

    pub fn press(&mut self, key: KeyCode) -> Option<Action> {
        match std::mem::replace(&mut self.mode, Mode::Browse) {
            Mode::Browse => self.browse(key),
            Mode::Type(field, text) => self.type_in(key, field, text),
            Mode::ConfirmRemove => self.confirm_remove(key),
        }
    }

    pub(super) fn current(&self) -> Option<&Profile> {
        self.profiles.get(self.selected)
    }

    /// The folder the person is in was told to use the selected profile.
    pub(super) fn is_told_here(&self) -> bool {
        let told = |profile: &Profile| profile.folders.get(&self.here.dir) == Some(&Link::Told);
        self.current().is_some_and(told)
    }

    fn browse(&mut self, key: KeyCode) -> Option<Action> {
        self.message = None;
        match key {
            KeyCode::Char('q') | KeyCode::Esc => return Some(Action::Quit),
            KeyCode::Char('n') => self.mode = Mode::Type(Field::NewProfile, String::new()),
            KeyCode::Char('o') => return Some(Action::Own),
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.profiles.len().saturating_sub(1));
            }
            _ => return self.on_any(key),
        }
        None
    }

    /// What every profile can do, the usual one included.
    fn on_any(&mut self, key: KeyCode) -> Option<Action> {
        let profile = self.current()?;
        let home = profile.home.clone();
        match key {
            KeyCode::Enter => Some(Action::Open(home)),
            KeyCode::Char('u') if self.is_told_here() => Some(Action::Unuse),
            KeyCode::Char('u') => Some(Action::Use(home)),
            KeyCode::Char('r') => {
                self.mode = Mode::Type(Field::Name, profile.name.clone());
                None
            }
            KeyCode::Char('s') if profile.kind != Kind::Own => Some(Action::Default(home)),
            _ if profile.kind != Kind::Usual => self.on_ours(key),
            _ => None,
        }
    }

    /// What envai does only to a profile it starts itself.
    fn on_ours(&mut self, key: KeyCode) -> Option<Action> {
        let profile = self.current()?;
        let home = profile.home.clone();
        let config = profile.record.as_ref().map(|record| &record.config);
        match key {
            KeyCode::Char('l') if profile.identity.signed_in => Some(Action::SignOut(home)),
            KeyCode::Char('l') => Some(Action::SignIn(home)),
            KeyCode::Char('v') => Some(Action::Update(home)),
            KeyCode::Char('d') => Some(Action::Doctor(home)),
            KeyCode::Char('c') => {
                let on = config.is_some_and(|config| config.confine);
                Some(Action::Confine(home, !on))
            }
            KeyCode::Char('b') => {
                let base = config.and_then(|config| config.base.as_ref());
                let base = base.map(|path| tilde(path, &self.home));
                self.mode = Mode::Type(Field::Base, base.unwrap_or_default());
                None
            }
            KeyCode::Char('x') if matches!(profile.kind, Kind::Made | Kind::Own) => {
                self.mode = Mode::ConfirmRemove;
                None
            }
            _ => None,
        }
    }

    fn type_in(&mut self, key: KeyCode, field: Field, mut text: String) -> Option<Action> {
        match key {
            KeyCode::Esc => return None,
            KeyCode::Enter => return self.typed(field, text),
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) => text.push(c),
            _ => {}
        }
        self.mode = Mode::Type(field, text);
        None
    }

    fn typed(&self, field: Field, text: String) -> Option<Action> {
        if field == Field::NewProfile {
            return Some(Action::Add(text));
        }
        let profile = self.current()?;
        let home = profile.home.clone();
        match field {
            Field::Name if text == profile.name => None,
            Field::Name => Some(Action::Rename(home, text)),
            Field::Base | Field::NewProfile => Some(Action::Base(home, text)),
        }
    }

    fn confirm_remove(&mut self, key: KeyCode) -> Option<Action> {
        match key {
            KeyCode::Char('y') => self.current().map(|p| Action::Remove(p.home.clone())),
            _ => None,
        }
    }
}
