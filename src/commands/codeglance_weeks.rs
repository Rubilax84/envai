//! What each Claude profile's agents looked up through codeglance this week,
//! counted away from the screen: one count reads a week of sessions.

use std::path::PathBuf;

use super::app::App;
use super::codeglance;
use crate::core::aside::Aside;
use crate::core::codeglance::week::{self, LIMIT, Week};
use crate::core::profile::Profile;
use crate::ui::dashboard::Glance;

/// The profile's home, and its week where it was counted.
pub type Counted = (PathBuf, Option<Week>);

/// The profile's home, and the codeglance that counts it.
type Job = (PathBuf, PathBuf);

pub struct Weeks {
    aside: Aside<Job, Counted>,
}

impl Weeks {
    pub fn start() -> Self {
        Self {
            aside: Aside::start(|(home, program): Job| {
                let week = week::of(&program, &home, LIMIT);
                (home, week)
            }),
        }
    }

    /// Asked when the dashboard opens and after each action, never on the
    /// clock: counting is the heaviest thing the dashboard asks.
    pub fn ask(&self, app: &App, profiles: &[Profile], glance: &Glance) {
        let Some(program) = codeglance::program(app) else {
            return;
        };
        for profile in week::counted(profiles, &glance.on) {
            self.aside.give((profile.home.clone(), program.clone()));
        }
    }

    pub fn done(&self) -> Vec<Counted> {
        self.aside.done()
    }
}
