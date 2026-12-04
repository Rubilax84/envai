//! What the dashboard holds and what a key does to it. `view` draws it.

mod absent;
mod board;
mod details;
mod dialog;
mod groups;
mod keys;
mod offer;
mod panel;
mod picker;
mod picker_view;
mod talks;
mod view;

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::core::agent::AgentKind;
use crate::core::folders::Folders;
use crate::core::fsutil::tilde;
use crate::core::named;
use crate::core::profile::{Kind, Link, Profile};
use crate::core::release::Version;
use crate::core::sessions::{Live, Session};
use crate::core::talks::Talk;
use crate::ui::ending::Ending;
use crate::ui::listing::Starts;
pub use board::Board;
pub use groups::Listed;
pub use offer::Offer;
use picker::Picked;
pub use picker::Picker;
pub use talks::Talks;

/// Lines a page key moves the details by.
const PAGE: u16 = 5;

/// What the person is typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    NewProfile,
    Base,
    Sites,
    Servers,
    NewGroup,
}

impl Field {
    /// A name is not made of nothing.
    fn is_a_name(self) -> bool {
        matches!(self, Self::Name | Self::NewProfile | Self::NewGroup)
    }
}

/// What is done only after a yes: it would have to be done all over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    SignOut,
    Remove,
    /// The group of this name is forgotten.
    Ungroup(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Type(Field, String),
    Confirm(Question),
    Pick(Picker),
    Talk(Talks),
    Groups(Listed),
    Board(Board),
    Offer(Offer),
}

/// What the person asked for; the command carries it out. A profile is
/// called by where it lives, which no rename changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Open(PathBuf),
    Resume(PathBuf, Talk),
    Use(PathBuf),
    Unuse,
    SignIn(PathBuf),
    SignOut(PathBuf),
    Rename(PathBuf, String),
    Default(PathBuf),
    Update(PathBuf),
    Confine(PathBuf, bool),
    Base(PathBuf, String),
    Give(PathBuf, Folders),
    Group(PathBuf, String, Folders),
    Ungroup(PathBuf, String),
    Sites(PathBuf, String),
    Servers(PathBuf, String),
    Doctor(PathBuf),
    Remove(PathBuf),
    Add(String),
    /// envai itself, not a Claude.
    Upgrade,
    /// The envai put on disk under the one that runs takes its place.
    Restart,
    /// The IDEs of this Mac.
    Ide,
    /// A login of its own for the folder the person is in.
    Own,
    /// codeglance on or off for the profile's agent.
    Codeglance(PathBuf, bool),
    /// codeglance installed, then on for the profile, where one asked.
    InstallCodeglance(Option<PathBuf>),
    /// The agent's own command installed.
    InstallAgent(AgentKind),
    /// An agent installed and never started, started where the person is.
    FirstStart(AgentKind),
}

/// Whether codeglance is installed, and which profiles' agents start it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Glance {
    pub installed: bool,
    pub on: BTreeSet<PathBuf>,
}

/// Where the person is, and what would start there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Here {
    pub dir: PathBuf,
    /// What each agent starts here, Claude's first.
    pub starts: Vec<Starts>,
}

impl Here {
    pub fn starts(&self, home: &Path) -> bool {
        self.starts.iter().any(|starts| starts.profile == home)
    }
}

pub struct Dashboard {
    pub profiles: Vec<Profile>,
    pub selected: usize,
    pub mode: Mode,
    pub message: Option<Result<String, String>>,
    pub here: Here,
    /// The envai that is out and not here.
    pub newer: Option<Version>,
    /// Another envai than this one, put on disk while it ran.
    pub installed: Option<Version>,
    /// The IDEs that start a Claude of their own and need not.
    pub ides: Vec<String>,
    /// The Claudes at work, and the time they were looked at.
    pub live: Live,
    /// When each profile's login runs out, where its Claude said.
    pub login_ends: BTreeMap<PathBuf, SystemTime>,
    pub now: SystemTime,
    pub codeglance: Glance,
    /// The agents whose own command this Mac lacks.
    pub missing: BTreeSet<AgentKind>,
    /// The agents that may be installed or started from here when they have
    /// no profile yet.
    pub offered: Vec<AgentKind>,
    pub(super) home: PathBuf,
    /// How far the details are scrolled. The screen holds it to what there is.
    scroll: Cell<u16>,
}

impl Dashboard {
    pub fn new(profiles: Vec<Profile>, here: Here, home: &Path) -> Self {
        let selected = profiles.iter().position(|p| here.starts(&p.home));
        let selected = selected.unwrap_or(0);
        Self {
            profiles,
            selected,
            mode: Mode::Browse,
            message: None,
            here,
            newer: None,
            installed: None,
            ides: Vec::new(),
            live: Live::new(),
            login_ends: BTreeMap::new(),
            now: SystemTime::now(),
            codeglance: Glance::default(),
            missing: BTreeSet::new(),
            offered: Vec::new(),
            home: home.to_path_buf(),
            scroll: Cell::new(0),
        }
    }

    /// A Claude that no longer says when its login ends has none to end.
    pub fn learn(&mut self, home: PathBuf, ends: Option<SystemTime>) {
        match ends {
            Some(ends) => self.login_ends.insert(home, ends),
            None => self.login_ends.remove(&home),
        };
    }

    /// Only a login that is there runs out.
    pub(super) fn ending(&self, profile: &Profile) -> Option<Ending> {
        let ends = self.login_ends.get(&profile.home)?;
        profile
            .identity
            .signed_in()
            .then(|| Ending::of(*ends, self.now))
    }

    /// Stays on the same profile, wherever it is in the list now, and on an
    /// absent agent until its first profile takes its place.
    pub fn reload(&mut self, profiles: Vec<Profile>, here: Here) {
        let was = self.current().map(|profile| profile.home.clone());
        let was_absent = self.absent_selected();
        let selected = self.selected;
        self.profiles = profiles;
        self.here = here;
        let found = self.profiles.iter().position(|p| match was_absent {
            Some(kind) => p.agent == kind,
            None => Some(&p.home) == was.as_ref(),
        });
        let absent = was_absent.and_then(|kind| self.absent().iter().position(|k| *k == kind));
        let absent = absent.map(|index| self.profiles.len() + index);
        let kept = selected.min(self.rows().saturating_sub(1));
        self.select(found.or(absent).unwrap_or(kept));
    }

    /// What was typed is not lost with the action: it is there to be put right.
    pub fn answer(&mut self, action: &Action, outcome: Result<String, String>) {
        if outcome.is_err() {
            self.mode = match action {
                Action::Rename(_, text) => Mode::Type(Field::Name, text.clone()),
                Action::Base(_, text) => Mode::Type(Field::Base, text.clone()),
                Action::Sites(_, text) => Mode::Type(Field::Sites, text.clone()),
                Action::Servers(_, text) => Mode::Type(Field::Servers, text.clone()),
                Action::Group(_, name, folders) => {
                    let picker = Picker::new(folders.clone(), &self.here.dir, &self.home);
                    Mode::Pick(picker.of_group(name))
                }
                _ => Mode::Browse,
            };
        }
        self.message = Some(outcome);
    }

    /// A key as the terminal sends it. Held with Control it means nothing
    /// here: the only way out is `q`, never a Ctrl-C or an Esc too many.
    pub fn hear(&mut self, key: KeyEvent) -> Option<Action> {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return None;
        }
        self.press(key.code)
    }

    pub fn press(&mut self, key: KeyCode) -> Option<Action> {
        match std::mem::replace(&mut self.mode, Mode::Browse) {
            Mode::Browse => self.browse(key),
            Mode::Type(field, text) => self.type_in(key, field, text),
            Mode::Confirm(question) => self.confirm(question, key),
            Mode::Pick(picker) => self.pick(picker, key),
            Mode::Talk(talks) => self.talk(talks, key),
            Mode::Groups(listed) => {
                self.in_groups(listed, key);
                None
            }
            Mode::Board(board) => {
                self.on_board(board, key);
                None
            }
            Mode::Offer(offer) => self.on_offer(offer, key),
        }
    }

    pub(super) fn current(&self) -> Option<&Profile> {
        self.profiles.get(self.selected)
    }

    pub(super) fn running(&self, home: &Path) -> &[Session] {
        self.live.get(home).map_or(&[], Vec::as_slice)
    }

    /// A profile with one folder of its own can be used in no other, and
    /// there it starts unasked.
    pub(super) fn can_be_used_here(&self) -> bool {
        self.current().is_some_and(|profile| {
            let own = profile.own_root();
            own.is_none_or(|root| root == self.here.dir && !self.here.starts(&profile.home))
        })
    }

    /// A profile of its own cannot be the one for everywhere else.
    pub(super) fn can_be_default(&self) -> bool {
        self.current()
            .is_some_and(|profile| profile.kind != Kind::Own && !profile.is_default)
    }

    /// The folder the person is in was told to use the selected profile.
    pub(super) fn is_told_here(&self) -> bool {
        let told = |profile: &Profile| profile.folders.get(&self.here.dir) == Some(&Link::Told);
        self.current().is_some_and(told)
    }

    fn browse(&mut self, key: KeyCode) -> Option<Action> {
        self.message = None;
        match key {
            KeyCode::Char('q') => return Some(Action::Quit),
            KeyCode::Char('n') => self.mode = Mode::Type(Field::NewProfile, String::new()),
            KeyCode::Char('o') => return Some(Action::Own),
            KeyCode::Char('e') if self.installed.is_some() => return Some(Action::Restart),
            KeyCode::Char('e') if self.newer.is_some() => return Some(Action::Upgrade),
            KeyCode::Char('i') if !self.ides.is_empty() => return Some(Action::Ide),
            KeyCode::Char('t') if self.codeglance.installed => {
                self.mode = Mode::Board(Board::of(self.here.dir.clone()));
            }
            KeyCode::Char('t') => self.mode = Mode::Offer(Offer::Codeglance(None)),
            KeyCode::Up | KeyCode::Char('k') => self.select(self.selected.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => {
                self.select((self.selected + 1).min(self.rows().saturating_sub(1)));
            }
            KeyCode::PageDown => self.scroll.set(self.scroll.get().saturating_add(PAGE)),
            KeyCode::PageUp => self.scroll.set(self.scroll.get().saturating_sub(PAGE)),
            _ => match self.absent_selected() {
                Some(kind) => return self.on_absent(kind, key),
                None => return self.on_any(key),
            },
        }
        None
    }

    fn select(&mut self, index: usize) {
        if index != self.selected {
            self.scroll.set(0);
        }
        self.selected = index;
    }

    /// What every profile can do, the usual one included.
    fn on_any(&mut self, key: KeyCode) -> Option<Action> {
        let profile = self.current()?;
        let home = profile.home.clone();
        let starts_it = matches!(key, KeyCode::Enter | KeyCode::Char('l' | 'a'));
        if starts_it && profile.starts_own_command() && self.missing.contains(&profile.agent) {
            self.mode = Mode::Offer(Offer::Agent(profile.agent));
            return None;
        }
        match key {
            KeyCode::Enter => Some(Action::Open(home)),
            KeyCode::Char('h') if profile.agent.is_claude() => {
                self.look_back(&home);
                None
            }
            KeyCode::Char('u') if self.is_told_here() => Some(Action::Unuse),
            KeyCode::Char('u') if self.can_be_used_here() => Some(Action::Use(home)),
            KeyCode::Char('r') => {
                self.mode = Mode::Type(Field::Name, profile.name.clone());
                None
            }
            KeyCode::Char('s') if self.can_be_default() => Some(Action::Default(home)),
            KeyCode::Char('a') if !self.codeglance.installed => {
                self.mode = Mode::Offer(Offer::Codeglance(Some(home)));
                None
            }
            KeyCode::Char('a') => {
                let on = self.codeglance.on.contains(&home);
                Some(Action::Codeglance(home, !on))
            }
            _ if profile.kind == Kind::Usual => None,
            _ if profile.agent.agent().is_managed() => self.on_ours(key),
            _ => self.on_kept(key),
        }
    }

    /// What envai does to any profile but the usual one: its login, and the
    /// profile itself where envai made it.
    fn on_kept(&mut self, key: KeyCode) -> Option<Action> {
        let profile = self.current()?;
        let home = profile.home.clone();
        match key {
            KeyCode::Char('l') if profile.identity.signed_in() => {
                self.mode = Mode::Confirm(Question::SignOut);
                None
            }
            KeyCode::Char('l') => Some(Action::SignIn(home)),
            KeyCode::Char('x') if matches!(profile.kind, Kind::Made | Kind::Own) => {
                self.mode = Mode::Confirm(Question::Remove);
                None
            }
            _ => None,
        }
    }

    /// What envai does only to a Claude it installs and starts itself.
    fn on_ours(&mut self, key: KeyCode) -> Option<Action> {
        let profile = self.current()?;
        let home = profile.home.clone();
        let config = profile.record.as_ref().map(|record| &record.config);
        match key {
            KeyCode::Char('v') => Some(Action::Update(home)),
            KeyCode::Char('d') => Some(Action::Doctor(home)),
            KeyCode::Char('c') => {
                let on = config.is_some_and(|config| config.confine);
                Some(Action::Confine(home, !on))
            }
            KeyCode::Char('f') => {
                let folders = config.map(Folders::of).unwrap_or_default();
                self.mode = Mode::Pick(Picker::new(folders, &self.here.dir, &self.home));
                None
            }
            KeyCode::Char('g') => {
                self.list_groups();
                None
            }
            KeyCode::Char('b') => {
                let base = config.and_then(|config| config.base.as_ref());
                let base = base.map(|path| tilde(path, &self.home));
                self.mode = Mode::Type(Field::Base, base.unwrap_or_default());
                None
            }
            KeyCode::Char('w') => {
                let sites = config.map(|config| named::show(&config.allow_net));
                self.mode = Mode::Type(Field::Sites, sites.unwrap_or_default());
                None
            }
            KeyCode::Char('m') => {
                let servers = config.map(|config| named::show(&config.allow_mcp));
                self.mode = Mode::Type(Field::Servers, servers.unwrap_or_default());
                None
            }
            _ => self.on_kept(key),
        }
    }

    fn type_in(&mut self, key: KeyCode, field: Field, mut text: String) -> Option<Action> {
        match key {
            KeyCode::Esc => {
                self.message = None;
                return None;
            }
            KeyCode::Enter if field.is_a_name() && text.is_empty() => {}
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

    fn typed(&mut self, field: Field, text: String) -> Option<Action> {
        match field {
            Field::NewProfile => return Some(Action::Add(text)),
            Field::NewGroup => {
                self.name_group(text);
                return None;
            }
            _ => {}
        }
        let profile = self.current()?;
        let home = profile.home.clone();
        match field {
            Field::Name if text == profile.name => None,
            Field::Name => Some(Action::Rename(home, text)),
            Field::Servers => Some(Action::Servers(home, text)),
            Field::Sites => Some(Action::Sites(home, text)),
            Field::Base | Field::NewProfile | Field::NewGroup => Some(Action::Base(home, text)),
        }
    }

    fn pick(&mut self, picker: Picker, key: KeyCode) -> Option<Action> {
        self.message = None;
        let group = picker.group.clone();
        match picker.press(key) {
            Picked::Going(picker) => self.mode = Mode::Pick(picker),
            Picked::Kept(picker) => {
                if let Some(name) = group {
                    return self.keep_group(picker, name);
                }
                let home = self.current()?.home.clone();
                return Some(Action::Give(home, picker.folders));
            }
            Picked::Dropped => {
                if let Some(name) = group {
                    self.back_to_groups(&name);
                }
            }
        }
        None
    }

    fn confirm(&mut self, question: Question, key: KeyCode) -> Option<Action> {
        if key != KeyCode::Char('y') {
            if let Question::Ungroup(name) = question {
                self.back_to_groups(&name);
            }
            return None;
        }
        let home = self.current()?.home.clone();
        Some(match question {
            Question::SignOut => Action::SignOut(home),
            Question::Remove => Action::Remove(home),
            Question::Ungroup(name) => Action::Ungroup(home, name),
        })
    }
}
