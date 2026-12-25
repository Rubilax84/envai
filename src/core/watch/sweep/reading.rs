//! What one profile's agent reads, checked by the rules and, where a judge
//! is set, judged.

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::{Judges, Share, StandIn, Watched};
use crate::core::scan::opinion::{self, Budget};
use crate::core::scan::{self, Bases, Place, Report, Trusted};

/// How each profile is read in one run.
pub struct Reading<'a> {
    pub config_dir: &'a Path,
    pub home: &'a Path,
    pub trusted: &'a Trusted,
    pub judges: Judges<'a>,
    pub stand_in: StandIn<'a>,
    /// When the judge stops.
    pub until: Instant,
}

/// What was found in one profile, but for what a person trusts.
pub struct Read {
    pub report: Report,
    /// The files read that no judge has looked at.
    pub unjudged: usize,
}

/// Every file `each` reads by itself, those it shares with others too.
pub fn read_by(each: &Watched, home: &Path, config_dir: &Path) -> Vec<PathBuf> {
    let instructions = each.agent.instructions();
    let places = instructions.instructions(&each.profile, home, home);
    scan::scan(&places, &bases(each, home), config_dir).read
}

fn bases(each: &Watched, home: &Path) -> Bases {
    Bases {
        home: home.to_path_buf(),
        project: None,
        dirs: vec![each.profile.clone()],
    }
}

impl Reading<'_> {
    /// `places` of `each` read, and judged where a judge is set.
    pub fn of(&self, each: &Watched, places: &[Place]) -> Read {
        let report = scan::scan(places, &bases(each, self.home), self.config_dir);
        let mut report = report.untrusted(self.trusted);
        for share in (self.judges)(each, &report.read) {
            report.add_untrusted(self.judged(&share, &each.profile), self.trusted);
        }
        let unjudged = opinion::kept(&report.read, self.trusted, self.config_dir).unjudged;
        Read { report, unjudged }
    }

    /// What the judge of `share` finds in its files, in the time that is left.
    fn judged(&self, share: &Share, profile: &Path) -> Vec<scan::Finding> {
        let judge = match &share.judge {
            Ok(judge) => judge,
            Err(why) => return vec![opinion::unavailable(profile, why)],
        };
        let budget = Budget {
            files: None,
            time: Some(self.until.saturating_duration_since(Instant::now())),
            at_once: Budget::ALL.at_once,
            apart: false,
            new_only: false,
        };
        opinion::routed(
            &**judge,
            &|| (self.stand_in)(&share.allowed),
            &share.files,
            self.trusted,
            self.config_dir,
            profile,
            budget,
        )
    }
}
