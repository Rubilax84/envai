//! When each profile's login runs out, asked of the profile's own Claude
//! away from the screen: one Claude takes a tenth of a second to answer.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use super::app::App;
use super::run;
use crate::core::account::{self, ASK};
use crate::core::aside::Aside;
use crate::core::nest::Nest;
use crate::core::paths::Paths;
use crate::core::profile::{Kind, Profile};
use crate::core::registry::Record;

/// A login renewed outside the dashboard is seen within this.
const AGAIN: Duration = Duration::from_secs(60 * 60);

/// The profile's home, and when its login ends if its Claude said.
pub type Deadline = (PathBuf, Option<SystemTime>);

enum Job {
    Nest(PathBuf, Box<(Nest, Record, Paths)>),
    Usual(PathBuf, PathBuf),
}

pub struct Deadlines {
    aside: Aside<Job, Deadline>,
    asked: Option<Instant>,
}

impl Deadlines {
    pub fn start() -> Self {
        Self {
            aside: Aside::start(answer),
            asked: None,
        }
    }

    /// Only a login that is there can run out. A profile whose Claude cannot
    /// be made ready is left unsaid, as it would be without envai.
    pub fn ask(&mut self, app: &App, profiles: &[Profile]) {
        for profile in profiles.iter().filter(|p| p.identity.signed_in()) {
            if let Some(job) = job(app, profile) {
                self.aside.give(job);
            }
        }
        self.asked = Some(Instant::now());
    }

    pub fn is_due(&self) -> bool {
        self.asked.is_none_or(|at| at.elapsed() >= AGAIN)
    }

    pub fn done(&self) -> Vec<Deadline> {
        self.aside.done()
    }
}

/// Asked from the home folder, never from the one the dashboard was opened
/// in: nobody started a Claude there, so its project's settings are not read.
fn job(app: &App, profile: &Profile) -> Option<Job> {
    let home = profile.home.clone();
    if profile.kind == Kind::Usual {
        return Some(Job::Usual(home, app.home().to_path_buf()));
    }
    let nest = app.nest_in(profile, app.home())?;
    let record = app.record(&nest).ok()?;
    Some(Job::Nest(home, Box::new((nest, record, app.paths.clone()))))
}

fn answer(job: Job) -> Deadline {
    let (home, said) = match job {
        Job::Nest(home, ready) => {
            let (nest, record, paths) = *ready;
            (home, account::read(&nest, &record, &paths))
        }
        Job::Usual(home, cwd) => {
            let mut claude = run::usual(&cwd);
            claude.args(ASK);
            (home, account::answer(claude))
        }
    };
    (home, said.ok().and_then(|account| account.login_ends()))
}
