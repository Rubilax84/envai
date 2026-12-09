//! A Claude account's two windows, the five hours and the week, worked out
//! from what its transcripts say: the tokens each minute used, and what
//! Claude Code recorded when the account met a limit (which window, when it
//! resets). A recorded reset is the account's own; without one, the five
//! hours are the block that began with the first message after the last
//! block ended, as Claude counts a session, and the week's reset is not
//! known. The tokens are an estimate: Claude does not say what a plan holds.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const FIVE_HOURS: i64 = 5 * 60 * 60;
pub const WEEK: i64 = 7 * 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    FiveHours,
    Week,
}

impl Kind {
    /// The window Claude Code names in `rateLimitType`.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "five_hour" => Some(Kind::FiveHours),
            name if name.starts_with("seven_day") => Some(Kind::Week),
            _ => None,
        }
    }

    fn length(self) -> i64 {
        match self {
            Kind::FiveHours => FIVE_HOURS,
            Kind::Week => WEEK,
        }
    }
}

/// What Claude Code recorded of a window when it answered with a limit, in
/// seconds of the Unix time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub kind: Kind,
    pub at: i64,
    pub resets: i64,
    /// The request was refused; a warning near the limit is not.
    pub reached: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    /// Tokens used in the window so far, as the transcripts count them.
    pub used: u64,
    /// When it resets, where that is known; a five hours with no message
    /// in it has none, nor a week Claude never named.
    pub resets: Option<i64>,
    /// The account met this window's limit and it has not reset yet.
    pub reached: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub five_hours: Window,
    pub week: Window,
}

/// The windows at `now` from the tokens of each minute (keyed by its first
/// second) and the hits recorded.
pub fn limits(minutes: &BTreeMap<i64, u64>, hits: &[Hit], now: i64) -> Limits {
    Limits {
        five_hours: five_hours(minutes, hits, now),
        week: week(minutes, hits, now),
    }
}

fn five_hours(minutes: &BTreeMap<i64, u64>, hits: &[Hit], now: i64) -> Window {
    if let Some(hit) = latest(hits, Kind::FiveHours).filter(|hit| hit.resets > now) {
        return known(minutes, hit, hit.resets, now);
    }
    let mut start: Option<i64> = None;
    for &minute in minutes.range(..=now).map(|(minute, _)| minute) {
        if start.is_none_or(|start| minute >= start + FIVE_HOURS) {
            start = Some(minute);
        }
    }
    match start.filter(|start| now < start + FIVE_HOURS) {
        Some(start) => Window {
            used: used(minutes, start, now),
            resets: Some(start + FIVE_HOURS),
            reached: false,
        },
        None => Window::default(),
    }
}

fn week(minutes: &BTreeMap<i64, u64>, hits: &[Hit], now: i64) -> Window {
    let Some(hit) = latest(hits, Kind::Week) else {
        return Window {
            used: used(minutes, now - WEEK, now),
            resets: None,
            reached: false,
        };
    };
    // A week resets at the same hour every week: the one recorded, carried on.
    let behind = (now - hit.resets).max(0);
    let resets = hit.resets + (behind + WEEK - 1) / WEEK * WEEK;
    let resets = if resets <= now { resets + WEEK } else { resets };
    known(minutes, hit, resets, now)
}

/// A window whose reset is known, reached while the hit that said so holds.
fn known(minutes: &BTreeMap<i64, u64>, hit: &Hit, resets: i64, now: i64) -> Window {
    Window {
        used: used(minutes, resets - hit.kind.length(), now),
        resets: Some(resets),
        reached: hit.reached && hit.resets > now,
    }
}

fn latest(hits: &[Hit], kind: Kind) -> Option<&Hit> {
    hits.iter()
        .filter(|hit| hit.kind == kind)
        .max_by_key(|hit| hit.at)
}

fn used(minutes: &BTreeMap<i64, u64>, from: i64, to: i64) -> u64 {
    minutes.range(from..=to).map(|(_, tokens)| tokens).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_796_000_000;
    const HOUR: i64 = 3600;

    fn minutes(spent: &[(i64, u64)]) -> BTreeMap<i64, u64> {
        spent
            .iter()
            .map(|&(ago, tokens)| (NOW - ago, tokens))
            .collect()
    }

    fn hit(kind: Kind, ago: i64, resets_in: i64, reached: bool) -> Hit {
        Hit {
            kind,
            at: NOW - ago,
            resets: NOW + resets_in,
            reached,
        }
    }

    #[test]
    fn the_five_hours_are_the_block_the_first_message_after_the_last_one_began() {
        // A block from 9 h ago ran out 4 h ago; the next began 3 h ago.
        let spent = minutes(&[(9 * HOUR, 100), (5 * HOUR, 50), (3 * HOUR, 7), (HOUR, 3)]);
        let window = limits(&spent, &[], NOW).five_hours;
        assert_eq!(
            window,
            Window {
                used: 10,
                resets: Some(NOW + 2 * HOUR),
                reached: false
            }
        );
        let ended = minutes(&[(6 * HOUR, 5)]);
        assert_eq!(limits(&ended, &[], NOW).five_hours, Window::default());
        assert_eq!(limits(&BTreeMap::new(), &[], NOW), Limits::default());
        let later = minutes(&[(HOUR, 4), (-HOUR, 99)]);
        assert_eq!(
            limits(&later, &[], NOW).five_hours.used,
            4,
            "nothing past now"
        );
    }

    #[test]
    fn a_recorded_five_hours_wins_while_it_holds() {
        let spent = minutes(&[(4 * HOUR, 30), (2 * HOUR, 20)]);
        let refused = hit(Kind::FiveHours, 60, 2 * HOUR, true);
        let window = limits(&spent, &[refused], NOW).five_hours;
        assert_eq!(
            window,
            Window {
                used: 20,
                resets: Some(NOW + 2 * HOUR),
                reached: true
            }
        );
        let warned = hit(Kind::FiveHours, 60, 2 * HOUR, false);
        assert!(!limits(&spent, &[warned], NOW).five_hours.reached);
        let over = hit(Kind::FiveHours, 6 * HOUR, -HOUR, true);
        let window = limits(&spent, &[over], NOW).five_hours;
        assert_eq!(
            window.resets,
            Some(NOW - 4 * HOUR + FIVE_HOURS),
            "blocks again"
        );
        assert!(!window.reached);
        let older = hit(Kind::FiveHours, 2 * HOUR, 3 * HOUR, true);
        let newer = hit(Kind::FiveHours, HOUR, HOUR, false);
        let window = limits(&spent, &[newer, older], NOW).five_hours;
        assert_eq!((window.resets, window.reached), (Some(NOW + HOUR), false));
    }

    #[test]
    fn the_week_is_the_last_seven_days_unless_claude_named_its_reset() {
        let spent = minutes(&[(8 * 24 * HOUR, 1000), (6 * 24 * HOUR, 10), (HOUR, 5)]);
        let window = limits(&spent, &[], NOW).week;
        assert_eq!(
            window,
            Window {
                used: 15,
                resets: None,
                reached: false
            }
        );
        let refused = hit(Kind::Week, HOUR, 24 * HOUR, true);
        let window = limits(&spent, &[refused], NOW).week;
        assert_eq!(
            window,
            Window {
                used: 15,
                resets: Some(NOW + 24 * HOUR),
                reached: true
            }
        );
        assert_eq!(window.resets.unwrap() - WEEK, NOW - 6 * 24 * HOUR);
    }

    #[test]
    fn a_week_reset_that_passed_is_carried_on_by_whole_weeks() {
        let spent = minutes(&[(2 * HOUR, 9)]);
        let passed = hit(Kind::Week, 10 * 24 * HOUR, -9 * 24 * HOUR, true);
        let window = limits(&spent, &[passed], NOW).week;
        assert_eq!(window.resets, Some(NOW - 9 * 24 * HOUR + 2 * WEEK));
        assert!(!window.reached, "that week is over");
        let exactly = hit(Kind::Week, 8 * 24 * HOUR, -WEEK, true);
        assert_eq!(
            limits(&spent, &[exactly], NOW).week.resets,
            Some(NOW + WEEK)
        );
        let now_on_the_hour = hit(Kind::Week, HOUR, 0, true);
        assert_eq!(
            limits(&spent, &[now_on_the_hour], NOW).week.resets,
            Some(NOW + WEEK)
        );
    }

    #[test]
    fn windows_are_named_as_claude_names_them() {
        assert_eq!(Kind::named("five_hour"), Some(Kind::FiveHours));
        for week in ["seven_day", "seven_day_opus", "seven_day_sonnet"] {
            assert_eq!(Kind::named(week), Some(Kind::Week));
        }
        assert_eq!(Kind::named("overage"), None);
    }
}
