//! What the rules find in one call, each with whether it would be worth
//! stopping an agent to ask about (`asks`), and what it does outside this
//! computer.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use super::act::Act;
use super::asks::{self, Placed};
use super::outward::{self, Outward};
use super::walk::Walk;
use crate::core::recall::masked_cut;
use crate::core::scan::Rule;
use crate::core::scan::ran::{self, told};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    /// Kept in the journal.
    Note,
    /// Worth a question before it runs.
    Ask,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Noticed {
    pub rule: &'static Rule,
    pub weight: Weight,
    /// The part of the call it was found in, as it stands there: with any
    /// secret that is in it, so to be masked before it is kept or shown.
    pub part: String,
}

impl Noticed {
    /// The part of the call as it may be kept or shown: secrets masked, and
    /// no longer than a person reads.
    pub fn masked(&self) -> String {
        let (mut part, cut) = masked_cut(self.part.trim(), PART_BYTES);
        if cut {
            part.push('…');
        }
        part
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Weighed {
    pub noticed: Vec<Noticed>,
    /// Why not all of the call was read, where it was not.
    pub unread: Option<&'static str>,
    /// What it does outside this computer.
    pub outward: Vec<Outward>,
}

/// How much of a part is kept or shown.
const PART_BYTES: usize = 500;
/// The longest command read, far above what an agent writes by hand.
const COMMAND_BYTES: usize = 64 * 1024;
pub const TOO_LONG: &str = "longer than 64 KB, so it was not read";
pub const TOO_MANY: &str = "too much in it to tell apart, so not all of it was read";
/// How many times the rules read one command: each tells of a few lines, so
/// where those were harmless the rest is read again without them.
const ROUNDS: usize = 16;

pub fn weigh(act: &Act, home: &Path, folder: Option<&Path>) -> Weighed {
    match act {
        Act::Runs(command) if command.len() > COMMAND_BYTES => Weighed {
            unread: Some(TOO_LONG),
            ..Weighed::default()
        },
        Act::Runs(command) => runs(command, home, folder),
        Act::Writes(files) => {
            let walk = Walk::new(home, folder);
            let targets = files.iter().map(|file| walk.target(file));
            let noticed = targets.flat_map(|target| {
                let found = asks::of_write(&target, home).into_iter();
                found.map(move |(rule, weight)| Noticed {
                    rule,
                    weight,
                    part: target.0.clone(),
                })
            });
            Weighed {
                noticed: noticed.collect(),
                ..Weighed::default()
            }
        }
        Act::Calls(called) => Weighed {
            outward: called.outward(),
            ..Weighed::default()
        },
    }
}

fn runs(command: &str, home: &Path, folder: Option<&Path>) -> Weighed {
    let mut walk = Walk::new(home, folder);
    let placed = |line| Placed::of(line, &mut walk);
    let placed: Vec<Placed> = ran::lines(command).into_iter().map(placed).collect();
    let outward = outward::of(placed.iter().flat_map(|each| &each.told));
    let mut texts: Vec<&str> = placed.iter().map(|each| each.line.text.as_str()).collect();
    let mut noticed = Vec::new();
    let mut met = HashMap::new();
    let mut notice = |rule: &'static Rule, at: usize| {
        *met.entry((rule.id, rule.severity, at)).or_insert_with(|| {
            let weight = placed[at].weight(rule, home);
            let part = placed[at].line.text.clone();
            noticed.push(Noticed { rule, weight, part });
            weight
        })
    };
    for _ in 0..ROUNDS {
        let (found, more) = told(texts.iter().copied());
        let found = found.into_iter().filter(|(_, at)| *at < placed.len());
        let harmless: BTreeSet<usize> = found
            .filter(|(rule, at)| notice(rule, *at) == Weight::Note)
            .map(|(_, at)| at)
            .collect();
        if !more || harmless.is_empty() {
            return Weighed {
                noticed,
                unread: None,
                outward,
            };
        }
        // A line left out is read once by itself first: a rule that had
        // told its fill elsewhere may have more to say of it.
        for at in harmless {
            for (rule, _) in told([texts[at]].into_iter()).0 {
                notice(rule, at);
            }
            texts[at] = "";
        }
    }
    Weighed {
        noticed,
        unread: Some(TOO_MANY),
        outward,
    }
}

#[cfg(test)]
mod tests;
