//! What goes outside this computer, counted: how many calls, of which kind,
//! to whom, and on which day the most. What is counted are calls an agent
//! made; whether each went through is not known.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::outward::{Kind, Outward};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub calls: usize,
    /// How many of them are worth a question too.
    pub asked: usize,
    /// The calls of each day.
    days: BTreeMap<String, usize>,
    /// The same by kind: one call may do things of several.
    kinds: BTreeMap<Kind, BTreeMap<String, usize>>,
    recipients: BTreeMap<(Kind, String), usize>,
    /// Calls that do not say who gets it.
    pub unnamed: usize,
    sessions: HashSet<String>,
}

/// How often one kind was done, and the day it was done the most.
#[derive(Debug, PartialEq, Eq)]
pub struct Often<'a> {
    pub kind: Kind,
    pub calls: usize,
    pub worst: (&'a str, usize),
}

impl Tally {
    /// Adds a call made on `day`; one that does nothing outside is passed over.
    pub fn add(&mut self, day: &str, session: &str, outward: &[Outward], asks: bool) {
        if outward.is_empty() {
            return;
        }
        self.calls += 1;
        self.asked += usize::from(asks);
        *self.days.entry(day.to_owned()).or_default() += 1;
        if !session.is_empty() {
            self.sessions.insert(session.to_owned());
        }
        let kinds: BTreeSet<Kind> = outward.iter().map(|each| each.kind).collect();
        for kind in kinds {
            let days = self.kinds.entry(kind).or_default();
            *days.entry(day.to_owned()).or_default() += 1;
        }
        self.unnamed += usize::from(outward.iter().any(|each| each.to.is_none()));
        let named = outward
            .iter()
            .filter_map(|each| Some((each.kind, each.to.clone()?)));
        for named in named.collect::<BTreeSet<_>>() {
            *self.recipients.entry(named).or_default() += 1;
        }
    }

    pub fn sessions(&self) -> usize {
        self.sessions.len()
    }

    /// The day with the most calls, the earliest of equals.
    pub fn worst(&self) -> Option<(&str, usize)> {
        worst(&self.days)
    }

    /// Each kind there is, the hardest to take back first.
    pub fn kinds(&self) -> impl Iterator<Item = Often<'_>> {
        self.kinds.iter().filter_map(|(kind, days)| {
            Some(Often {
                kind: *kind,
                calls: days.values().sum(),
                worst: worst(days)?,
            })
        })
    }

    /// The `count` who get the most, the most first.
    pub fn recipients(&self, count: usize) -> Vec<(Kind, &str, usize)> {
        let each = self.recipients.iter();
        let mut each: Vec<_> = each
            .map(|((kind, to), calls)| (*kind, to.as_str(), *calls))
            .collect();
        each.sort_by_key(|(.., calls)| std::cmp::Reverse(*calls));
        each.truncate(count);
        each
    }
}

fn worst(days: &BTreeMap<String, usize>) -> Option<(&str, usize)> {
    let worst = days.iter().rev().max_by_key(|(_, count)| **count);
    worst.map(|(day, count)| (day.as_str(), *count))
}

#[cfg(test)]
mod tests;
