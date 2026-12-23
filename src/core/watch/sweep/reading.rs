//! What one profile's agent reads, checked by the rules and, where a judge
//! is set, judged.

use std::path::Path;
use std::time::Instant;

use super::{Judges, StandIn, Watched};
use crate::core::scan::judge::Model;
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

impl Reading<'_> {
    /// `places` of `each` read, and judged where a judge is set.
    pub fn of(&self, each: &Watched, places: &[Place]) -> Read {
        let bases = Bases {
            home: self.home.to_path_buf(),
            project: None,
            dirs: vec![each.profile.clone()],
        };
        let mut report = scan::scan(places, &bases, self.config_dir).untrusted(self.trusted);
        match (self.judges)(each) {
            Some(Ok(judge)) => {
                let added = self.judged(&*judge, &report, &each.profile);
                report.findings.extend(added);
            }
            Some(Err(why)) => report
                .findings
                .push(opinion::unavailable(&each.profile, &why)),
            None => {}
        }
        let unjudged = opinion::kept(&report.read, self.trusted, self.config_dir).unjudged;
        Read { report, unjudged }
    }

    /// What `judge` finds in the files read, in the time that is left.
    fn judged(&self, judge: &dyn Model, report: &Report, profile: &Path) -> Vec<scan::Finding> {
        let budget = Budget {
            files: None,
            time: Some(self.until.saturating_duration_since(Instant::now())),
            at_once: Budget::ALL.at_once,
            apart: false,
            new_only: false,
        };
        opinion::routed(
            judge,
            self.stand_in,
            &report.read,
            self.trusted,
            self.config_dir,
            profile,
            budget,
        )
    }
}
