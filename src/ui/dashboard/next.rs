//! What a key leaves on the screen. A key's meaning is read through
//! `Facts`, which cannot change the dashboard; each mode's handler answers
//! with a `Next`, and `Dashboard::press` puts it in place.

use std::path::Path;

use super::screen::Screen;
use super::{Action, Dashboard, Look, Mode, Rows, Seen};
use crate::core::profile::Profile;

/// What a key's meaning depends on.
pub(super) struct Facts<'a> {
    pub rows: &'a Rows,
    pub seen: &'a Seen,
    pub home: &'a Path,
    pub look: &'a Look,
}

impl<'a> Facts<'a> {
    pub fn of(dashboard: &'a Dashboard) -> Self {
        Self {
            rows: &dashboard.rows,
            seen: &dashboard.seen,
            home: &dashboard.home,
            look: &dashboard.look,
        }
    }

    /// The same for what is drawn: it says what a key would do now.
    pub fn shown_on(screen: &Screen<'a>) -> Self {
        Self {
            rows: screen.rows,
            seen: screen.seen,
            home: screen.home,
            look: screen.look,
        }
    }

    /// Whether the main screen has the selected profile's details on it.
    pub fn shows_details(&self) -> bool {
        self.look.skin.arrangement.shows_details()
    }

    /// Whether the profile starts a command this computer does not have.
    pub fn lacks_agent_of(&self, profile: &Profile) -> bool {
        profile.starts_own_command() && self.seen.is_missing(profile.agent)
    }
}

/// The line under the profiles after a key.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) enum Said {
    /// What it said before stays.
    #[default]
    Kept,
    Cleared,
    Shown(Result<String, String>),
}

/// The mode the screen goes on in, its line, and what envai is to do. The
/// default goes back to the profiles and does nothing.
#[derive(Debug, Default)]
pub(super) struct Next {
    pub mode: Mode,
    pub said: Said,
    pub action: Option<Action>,
}

impl Next {
    pub fn to(mode: Mode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    pub fn act(action: Action) -> Self {
        Self {
            action: Some(action),
            ..Self::default()
        }
    }

    pub fn shown(self, said: Result<String, String>) -> Self {
        Self {
            said: Said::Shown(said),
            ..self
        }
    }

    /// The line goes, unless this key put one there.
    pub fn or_cleared(self) -> Self {
        match self.said {
            Said::Kept => Self {
                said: Said::Cleared,
                ..self
            },
            _ => self,
        }
    }
}
