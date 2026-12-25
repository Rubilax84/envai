//! What a journal comes to: how often an agent would have been stopped for
//! a question, on which rules, and what those calls were; and what went
//! outside this computer.

use std::collections::BTreeMap;

use super::journal::{Day, Record};
use super::tally::Tally;

/// How many of the latest calls worth a question are told of.
const LATEST: usize = 10;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// The calls worth a question on each day that has any record.
    pub days: BTreeMap<String, usize>,
    /// How many of them each rule is in, the most first.
    pub rules: Vec<(String, usize)>,
    /// Calls only noted.
    pub noted: usize,
    /// Calls not read whole.
    pub unread: usize,
    /// The latest worth a question, oldest first.
    pub latest: Vec<Record>,
    /// What went outside, counted apart from all of the above.
    pub outward: Tally,
    /// The days not all that went outside is known of.
    pub cut: Vec<String>,
}

impl Summary {
    /// Of `days`, oldest first.
    pub fn of(days: impl IntoIterator<Item = Day>) -> Self {
        let mut summary = Self::default();
        let mut rules: BTreeMap<String, usize> = BTreeMap::new();
        for day in days {
            summary.cut.extend(day.cut.then(|| day.name.clone()));
            let asked = summary.days.entry(day.name.clone()).or_default();
            for record in day.records {
                let (session, asks) = (&record.session, record.asks());
                summary
                    .outward
                    .add(&day.name, session, &record.outward, asks);
                summary.unread += usize::from(record.unread.is_some());
                if !record.asks() {
                    summary.noted += usize::from(!record.found.is_empty());
                    continue;
                }
                *asked += 1;
                let asks = record.found.iter().filter(|found| found.asks);
                let mut named: Vec<&str> = asks.map(|found| found.rule.as_str()).collect();
                named.sort_unstable();
                named.dedup();
                for rule in named {
                    *rules.entry(rule.to_owned()).or_default() += 1;
                }
                summary.latest.push(record);
            }
            let old = summary.latest.len().saturating_sub(LATEST);
            summary.latest.drain(..old);
        }
        summary.rules = rules.into_iter().collect();
        summary
            .rules
            .sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        summary
    }

    pub fn asked(&self) -> usize {
        self.days.values().sum()
    }

    /// The day with the most calls worth a question, the earliest of equals.
    pub fn worst(&self) -> Option<(&str, usize)> {
        let days = self.days.iter().rev().filter(|(_, count)| **count > 0);
        let worst = days.max_by_key(|(_, count)| **count);
        worst.map(|(day, count)| (day.as_str(), *count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::guard::journal::Found;
    use crate::core::guard::outward::{Kind, Outward};

    fn record(rules: &[(&str, bool)], unread: bool) -> Record {
        let found = rules.iter().map(|(rule, asks)| Found {
            rule: (*rule).to_owned(),
            asks: *asks,
            part: "x".to_owned(),
        });
        Record {
            time: "2026-12-08T10:00:00".to_owned(),
            agent: AgentKind::Claude,
            session: "s".to_owned(),
            folder: None,
            found: found.collect(),
            unread: unread.then(|| "long".to_owned()),
            outward: Vec::new(),
            took_us: 1,
        }
    }

    fn day(name: &str, records: Vec<Record>) -> Day {
        Day {
            name: name.to_owned(),
            records,
            cut: false,
        }
    }

    #[test]
    fn what_goes_outside_is_counted_apart() {
        let push = |mut record: Record| {
            record.outward = vec![Outward {
                kind: Kind::Push,
                to: Some("origin main".to_owned()),
            }];
            record
        };
        let records = vec![
            push(record(&[], false)),
            push(record(&[("a", true)], false)),
            push(record(&[("c", false)], false)),
            record(&[("a", true)], false),
        ];
        let mut full = day("2", vec![]);
        full.cut = true;
        let summary = Summary::of([day("1", records), full]);
        assert_eq!((summary.asked(), summary.noted), (2, 1));
        assert_eq!((summary.outward.calls, summary.outward.asked), (3, 1));
        assert_eq!(summary.outward.worst(), Some(("1", 3)));
        assert_eq!(summary.cut, ["2"]);
    }

    #[test]
    fn calls_are_counted_by_day_and_by_rule() {
        let first = vec![
            record(
                &[("a", true), ("a", true), ("b", true), ("c", false)],
                false,
            ),
            record(&[("c", false)], false),
            record(&[], true),
        ];
        let second = vec![record(&[("b", true)], false)];
        let summary = Summary::of([day("1", first), day("2", second), day("3", vec![])]);
        assert_eq!(summary.asked(), 2);
        assert_eq!(summary.days.len(), 3);
        assert_eq!(summary.rules, [("b".to_owned(), 2), ("a".to_owned(), 1)]);
        assert_eq!((summary.noted, summary.unread), (1, 1));
        assert_eq!(summary.latest.len(), 2);
        assert_eq!(summary.worst(), Some(("1", 1)));
    }

    #[test]
    fn only_the_latest_are_told_of() {
        let many = |count| std::iter::repeat_n(record(&[("a", true)], false), count).collect();
        let mut last = record(&[("b", true)], false);
        last.session = "last".to_owned();
        let days = [day("1", many(LATEST + 5)), day("2", vec![last])];
        let summary = Summary::of(days);
        assert_eq!(summary.latest.len(), LATEST);
        assert_eq!(summary.latest.last().unwrap().session, "last");
        assert_eq!(summary.worst(), Some(("1", LATEST + 5)));
    }

    #[test]
    fn an_empty_journal_has_no_worst_day() {
        assert_eq!(Summary::of([]).worst(), None);
        assert_eq!(Summary::of([day("1", vec![])]).worst(), None);
    }
}
