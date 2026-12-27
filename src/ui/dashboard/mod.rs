//! What the dashboard holds and what a key does to it. `view` draws it.

mod absent;
mod all_keys;
mod board;
mod colours;
mod details;
mod details_page;
mod dialog;
mod facts;
mod finding;
mod fit;
mod footer;
mod glance;
mod glimpse;
mod groups;
mod header;
mod key_table;
mod keys;
mod level;
mod limit_rows;
mod limits_display;
mod limits_view;
mod list;
mod loosening;
mod next;
mod offer;
mod options;
mod pace;
mod page;
mod paint;
mod panel;
mod picker;
mod picker_view;
mod press;
mod profile_keys;
mod quarantine;
mod quarantine_view;
mod rooms;
mod rooms_asked;
mod rooms_decision;
mod rooms_list;
mod rooms_reopen;
mod rooms_row;
mod rooms_seen;
mod rooms_view;
mod rows;
mod screen;
mod scroll;
mod scrollbar;
mod seen;
mod session_rows;
mod sessions_view;
mod settings;
mod settings_view;
mod shade;
mod sheet;
mod skin;
mod skin_picker;
mod switch;
mod talks;
mod talks_view;
mod tones;
mod usage;
mod view;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::core::agent::AgentKind;
use crate::core::codeglance;
use crate::core::config::Key;
use crate::core::folders::Folders;
use crate::core::profile::Profile;
use crate::core::programs::Getting;
use crate::core::release::Version;
use crate::core::talks::Talk;
use crate::ui::listing::Starts;
pub use all_keys::AllKeys;
pub use board::Board;
pub use colours::Depth;
pub use details_page::DetailsPage;
pub use groups::Listed;
pub use offer::Offer;
pub use paint::Paint;
pub use picker::Picker;
pub use quarantine::{Ask, Due, FirstRun, Item, Quarantine, Shelf, Watching};
pub use rooms::RoomsView;
pub use rooms_asked::RoomAsk;
pub use rooms_decision::DecisionPage;
pub use rooms_reopen::Reopening;
pub(crate) use rooms_view::fit_words;
pub use rows::Rows;
pub use seen::Seen;
pub use settings::Settings;
#[cfg(test)]
pub(crate) use skin::drawn::BOTH;
pub use skin::{Look, SKINS, Skin};
pub use skin_picker::SkinPicker;
pub use talks::Talks;
pub use tones::Role;

/// What the person is typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    NewProfile,
    NewGroup,
    /// What an option of the profile is to be.
    Option(Key),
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
    /// The option gets this value, which does what the sentence says.
    Set(Key, String, &'static str),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Browse,
    Type(Field, String),
    Confirm(Question),
    Pick(Picker),
    Talk(Talks),
    Groups(Listed),
    Board(Board),
    Usage(usize),
    /// All of the selected profile.
    Details(DetailsPage),
    /// Every key of the main screen.
    Keys(AllKeys),
    Offer(Offer),
    Quarantine(Quarantine),
    /// The question of the quarantine that turns the watch on or off, asked
    /// away from it.
    Watch(Quarantine),
    Rooms(RoomsView),
    /// The decision that holds, asked for from the rooms.
    Decision(DecisionPage),
    /// The new fact a room is reopened for, being typed over the rooms.
    Reopen(Reopening),
    Skins(SkinPicker),
    Settings(Settings),
}

/// How a mode stands to the main screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stands {
    /// The main screen itself is what one looks at.
    Board,
    /// A screen of its own in place of the profiles.
    Page,
    /// Something asked or chosen over the profiles.
    Dialog,
}

impl Mode {
    fn stands(&self) -> Stands {
        match self {
            // The screen behind the skins is what one chooses by.
            Mode::Browse | Mode::Skins(_) => Stands::Board,
            Mode::Usage(_)
            | Mode::Details(_)
            | Mode::Keys(_)
            | Mode::Quarantine(_)
            | Mode::Rooms(_)
            | Mode::Decision(_) => Stands::Page,
            Mode::Settings(open) => open
                .over
                .as_ref()
                .map_or(Stands::Page, |over| over.stands()),
            Mode::Type(..)
            | Mode::Confirm(_)
            | Mode::Pick(_)
            | Mode::Talk(_)
            | Mode::Groups(_)
            | Mode::Board(_)
            | Mode::Watch(_)
            | Mode::Reopen(_)
            | Mode::Offer(_) => Stands::Dialog,
        }
    }

    /// What the next key goes to: what stands over the settings, else itself.
    pub fn front(&self) -> &Mode {
        match self {
            Mode::Settings(Settings {
                over: Some(over), ..
            }) => over.front(),
            mode => mode,
        }
    }

    fn front_mut(&mut self) -> &mut Mode {
        match self {
            Mode::Settings(Settings {
                over: Some(over), ..
            }) => over.front_mut(),
            mode => mode,
        }
    }

    /// `dialog` with this mode to come back to, where one comes back to it.
    fn under(self, dialog: Mode) -> Mode {
        match self {
            Mode::Settings(open) => Mode::Settings(open.under(dialog)),
            _ => dialog,
        }
    }

    /// The rooms, also behind what was opened from them.
    fn rooms(&self) -> Option<&RoomsView> {
        match self {
            Mode::Rooms(view) => Some(view),
            Mode::Decision(page) => Some(&page.view),
            Mode::Reopen(open) => Some(&open.view),
            _ => None,
        }
    }

    /// The quarantine whose question may wait for something to be read.
    pub fn quarantine(&mut self) -> Option<&mut Quarantine> {
        match self.front_mut() {
            Mode::Quarantine(open) | Mode::Watch(open) => Some(open),
            _ => None,
        }
    }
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
    /// An option of the profile, as it would be typed after `envai config`.
    Set(PathBuf, Key, String),
    /// The folders to read and to change, both at once.
    Give(PathBuf, Folders),
    Group(PathBuf, String, Folders),
    Ungroup(PathBuf, String),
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
    /// The newest codeglance installed in place of the one there.
    UpgradeCodeglance,
    /// The agent's own command installed.
    InstallAgent(AgentKind),
    /// An agent installed and never started, started where the person is.
    FirstStart(AgentKind),
    /// What the watch moved, by its id: put back and trusted as it is.
    Restore(String),
    /// What the watch moved, deleted for good.
    Forget(String),
    /// Shown in the file manager.
    Reveal(String),
    /// The watch turned on or off.
    Watch(bool),
    /// Something of a room and its reviews.
    Room(RoomAsk),
    /// The skin worn from now on, and kept for the next time.
    Wear(&'static Skin),
}

/// Whether codeglance is installed, which version, which profiles' agents
/// start it, and how this Mac installs it and brings it up to date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glance {
    pub installed: bool,
    /// What the installed one says it is, where it says.
    pub version: Option<Version>,
    pub on: BTreeSet<PathBuf>,
    /// Codex homes whose codeglance entries wait for /hooks in Codex.
    pub waiting: BTreeSet<PathBuf>,
    pub install: Getting,
    pub upgrade: Getting,
}

/// Nothing installed, and cargo to install it until the loop looks.
impl Default for Glance {
    fn default() -> Self {
        Self {
            installed: false,
            version: None,
            on: BTreeSet::new(),
            waiting: BTreeSet::new(),
            install: codeglance::CARGO,
            upgrade: codeglance::CARGO,
        }
    }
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

/// The list, what the loop sees around it, and what the person is doing:
/// each has its own type, and a key or the screen reads them together.
pub struct Dashboard {
    pub rows: Rows,
    pub seen: Seen,
    pub mode: Mode,
    pub message: Option<Result<String, String>>,
    /// What it is drawn in: the first skin in 24-bit colour, until who runs it
    /// says which was chosen and what the terminal can show.
    pub look: Look,
    pub(super) home: PathBuf,
}

impl Dashboard {
    pub fn new(profiles: Vec<Profile>, here: Here, home: &Path) -> Self {
        Self {
            rows: Rows::new(profiles, here),
            seen: Seen::new(),
            mode: Mode::Browse,
            message: None,
            look: Look::new(SKINS, SKINS[0], Depth::True),
            home: home.to_path_buf(),
        }
    }

    /// Skins open to choose from are drawn in it too.
    pub fn wear(&mut self, look: Look) {
        self.look = look;
        if let Mode::Skins(open) = self.mode.front_mut() {
            open.look = look;
        }
    }
}
