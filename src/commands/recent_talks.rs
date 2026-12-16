//! Each Claude profile's newest conversations, for the dashboard's table of
//! sessions: read away from the screen, since each is the end of a file.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::core::agent::AgentKind;
use crate::core::aside::Aside;
use crate::core::profile::Profile;
use crate::core::talks::{self, Talk};

/// A conversation begun in another window is listed within this.
const AGAIN: Duration = Duration::from_secs(10);

/// How many the table can show.
pub const MOST: usize = 6;

/// The profile's home, and its newest conversations.
pub type Recent = (PathBuf, Vec<Talk>);

pub struct Watch {
    aside: Aside<PathBuf, Recent>,
    asked: Option<Instant>,
}

impl Watch {
    pub fn start() -> Self {
        Self {
            aside: Aside::start(|home: PathBuf| {
                let found = talks::recent(&home, MOST);
                (home, found)
            }),
            asked: None,
        }
    }

    pub fn ask(&mut self, profiles: &[Profile]) {
        let claudes = profiles.iter().filter(|p| p.agent == AgentKind::Claude);
        for profile in claudes {
            self.aside.give(profile.home.clone());
        }
        self.asked = Some(Instant::now());
    }

    pub fn is_due(&self) -> bool {
        self.asked.is_none_or(|at| at.elapsed() >= AGAIN)
    }

    pub fn done(&self) -> Vec<Recent> {
        self.aside.done()
    }
}
