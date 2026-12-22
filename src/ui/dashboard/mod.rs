//! What the dashboard holds and what a key does to it. `view` draws it.

mod absent;
mod board;
mod colours;
mod details;
mod dialog;
mod facts;
mod footer;
mod glance;
mod groups;
mod keys;
mod level;
mod limits_display;
mod limits_view;
mod list;
mod next;
mod offer;
mod paint;
mod panel;
mod picker;
mod picker_view;
mod press;
mod profile_keys;
mod quarantine;
mod quarantine_view;
mod rooms;
mod rooms_seen;
mod rooms_view;
mod rows;
mod screen;
mod section;
mod seen;
mod session_rows;
mod sessions_view;
mod shade;
mod talks;
mod tones;
mod usage;
mod view;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::core::agent::AgentKind;
use crate::core::codeglance;
use crate::core::folders::Folders;
use crate::core::profile::Profile;
use crate::core::programs::Getting;
use crate::core::release::Version;
use crate::core::talks::Talk;
use crate::ui::listing::Starts;
pub use board::Board;
pub use colours::Depth;
pub use groups::Listed;
pub use offer::Offer;
pub use paint::Paint;
pub use picker::Picker;
pub use quarantine::{Ask, Due, FirstRun, Item, Quarantine, Shelf, Watching};
pub use rooms::RoomsView;
pub(crate) use rooms_view::fit_words;
pub use rows::Rows;
pub use seen::Seen;
pub use talks::Talks;
pub use tones::{Role, Tones};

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
    Offer(Offer),
    Quarantine(Quarantine),
    Rooms(RoomsView),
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
    /// What it is drawn in: 24-bit colour until who runs it says what the
    /// terminal can show.
    pub paint: Paint,
    pub(super) home: PathBuf,
}

impl Dashboard {
    pub fn new(profiles: Vec<Profile>, here: Here, home: &Path) -> Self {
        Self {
            rows: Rows::new(profiles, here),
            seen: Seen::new(),
            mode: Mode::Browse,
            message: None,
            paint: Paint::new(&Tones::CLASSIC, Depth::True),
            home: home.to_path_buf(),
        }
    }
}
