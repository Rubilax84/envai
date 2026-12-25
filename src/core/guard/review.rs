//! A review of finished sessions: every call of their transcripts weighed
//! as the hook weighs one before it runs. A transcript lies where the agent
//! itself can write, so a review tells what it says and proves nothing.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use super::act::Act;
use super::outward::mcp::Verb;
use super::tally::Tally;
use super::transcripts::{self, Past};
use super::weigh::{Weight, weigh};
use crate::core::recall::{Since, TranscriptRef};

/// One call worth a look, with its secrets masked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flagged {
    /// `YYYY-MM-DD HH:MM`, universal time, of the first of them.
    pub time: String,
    /// The session as recall shows it.
    pub session: String,
    pub rule: &'static str,
    pub why: &'static str,
    pub weight: Weight,
    pub part: String,
    /// How many times the session did it.
    pub times: usize,
}

#[derive(Debug, Default)]
pub struct Review {
    /// Calls that run a command or write to a file.
    pub calls: usize,
    /// Calls whose commands the transcript does not tell.
    pub untold: usize,
    /// Calls not read whole.
    pub unread: usize,
    pub flagged: Vec<Flagged>,
    /// What went outside this computer.
    pub outward: Tally,
    /// Calls of MCP tools whose names do not say whether they change anything.
    pub unknown: usize,
    ids: HashSet<String>,
}

impl Review {
    /// Adds the calls of `transcript`, those `since` keeps.
    pub fn add(
        &mut self,
        transcript: &TranscriptRef,
        since: Option<&Since>,
        home: &Path,
    ) -> io::Result<()> {
        let from = self.flagged.len();
        let session = transcript.address.to_string();
        self.untold += transcripts::read(transcript.format, &transcript.path, |past| {
            if since.is_none_or(|since| since.keeps(&past.time)) {
                self.call(past, &session, from, home);
            }
        })?;
        Ok(())
    }

    /// One call; `from` is where what was flagged of its session starts.
    fn call(&mut self, past: Past, session: &str, from: usize, home: &Path) {
        // A session gone on with holds the calls of the one before it.
        if past.id.is_some_and(|id| !self.ids.insert(id)) {
            return;
        }
        match &past.act {
            Act::Runs(_) | Act::Writes(_) => self.calls += 1,
            Act::Calls(called) => self.unknown += usize::from(called.verb == Verb::Unknown),
        }
        let weighed = weigh(&past.act, home, past.folder.as_deref());
        self.unread += usize::from(weighed.unread.is_some());
        let asks = weighed.noticed.iter();
        let asks = asks.map(|each| each.weight).max() == Some(Weight::Ask);
        let day = past.time.split(' ').next().unwrap_or_default();
        self.outward.add(day, session, &weighed.outward, asks);
        for noticed in weighed.noticed {
            let part = noticed.masked();
            let same = |each: &&mut Flagged| {
                each.rule == noticed.rule.id && each.weight == noticed.weight && each.part == part
            };
            if let Some(same) = self.flagged[from..].iter_mut().find(same) {
                same.times += 1;
                continue;
            }
            self.flagged.push(Flagged {
                time: past.time.clone(),
                session: session.to_owned(),
                rule: noticed.rule.id,
                why: noticed.rule.why,
                weight: noticed.weight,
                part,
                times: 1,
            });
        }
    }

    /// What is worth `weight` or more, oldest first.
    pub fn worth(&self, weight: Weight) -> Vec<&Flagged> {
        let mut worth: Vec<&Flagged> = self.flagged.iter().collect();
        worth.retain(|each| each.weight >= weight);
        worth.sort_by(|a, b| a.time.cmp(&b.time));
        worth
    }
}

#[cfg(test)]
mod tests;
