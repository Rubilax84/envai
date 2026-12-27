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
    /// Tokens the window had held when the account was last refused in
    /// it: the one measure of what its plan allows that the transcripts
    /// give. None where it was never refused in what is kept.
    #[serde(default)]
    pub cap: Option<u64>,
    /// The share of the window Anthropic says is used, whole percent: the
    /// account's own count, which `used` and `cap` only estimate. None where
    /// the numbers come from the transcripts.
    #[serde(default)]
    pub reported: Option<u8>,
}

impl Window {
    /// How much of the window is used, whole percent: what Anthropic said,
    /// else 100 once refused, else the share of the cap. None where nothing
    /// says what the window holds.
    pub fn percent(&self) -> Option<u8> {
        if let Some(reported) = self.reported {
            return Some(reported.min(100));
        }
        if self.reached {
            return Some(100);
        }
        let cap = self.cap.filter(|cap| *cap > 0)?;
        let share = u128::from(self.used) * 100 / u128::from(cap);
        Some(share.min(100) as u8)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub five_hours: Window,
    pub week: Window,
    /// When Anthropic's count was told, in seconds of the Unix time. None for
    /// an estimate, which is of now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed: Option<i64>,
}

impl Limits {
    /// Both windows are Anthropic's own count, not an estimate.
    pub fn is_reported(&self) -> bool {
        self.five_hours.reported.is_some() && self.week.reported.is_some()
    }

    /// A window has reset by `now`, so what was worked out before is out of
    /// date whatever its age.
    pub fn outdated_at(&self, now: i64) -> bool {
        [self.five_hours, self.week]
            .iter()
            .any(|window| window.resets.is_some_and(|resets| resets <= now))
    }
}

/// The windows at `now` from the tokens of each minute (keyed by its first
/// second) and the hits recorded.
pub fn limits(minutes: &BTreeMap<i64, u64>, hits: &[Hit], now: i64) -> Limits {
    let capped = |window: Window, kind| Window {
        cap: cap(minutes, hits, kind),
        ..window
    };
    Limits {
        five_hours: capped(five_hours(minutes, hits, now), Kind::FiveHours),
        week: capped(week(minutes, hits, now), Kind::Week),
        observed: None,
    }
}

/// What the window held at the last time the account was refused in one.
fn cap(minutes: &BTreeMap<i64, u64>, hits: &[Hit], kind: Kind) -> Option<u64> {
    let refused = hits
        .iter()
        .filter(|hit| hit.kind == kind && hit.reached)
        .max_by_key(|hit| hit.at)?;
    let held = used(
        minutes,
        refused.resets.saturating_sub(kind.length()),
        refused.at,
    );
    Some(held).filter(|held| *held > 0)
}

fn five_hours(minutes: &BTreeMap<i64, u64>, hits: &[Hit], now: i64) -> Window {
    let latest = latest(hits, Kind::FiveHours);
    if let Some(hit) = latest.filter(|hit| hit.resets > now) {
        return known(minutes, hit, hit.resets, now);
    }
    // A reset the account named is where its next block begins: the blocks
    // before it are not counted again from the oldest message kept.
    let since = latest.map_or(i64::MIN, |hit| hit.resets);
    let mut start: Option<i64> = None;
    for &minute in minutes.range(since..=now).map(|(minute, _)| minute) {
        if start.is_none_or(|start| minute >= start.saturating_add(FIVE_HOURS)) {
            start = Some(minute);
        }
    }
    match start.filter(|start| now < start.saturating_add(FIVE_HOURS)) {
        Some(start) => Window {
            used: used(minutes, start, now),
            resets: Some(start.saturating_add(FIVE_HOURS)),
            ..Window::default()
        },
        None => Window::default(),
    }
}

fn week(minutes: &BTreeMap<i64, u64>, hits: &[Hit], now: i64) -> Window {
    let Some(hit) = latest(hits, Kind::Week) else {
        return Window {
            used: used(minutes, now.saturating_sub(WEEK), now),
            resets: None,
            reached: false,
            ..Window::default()
        };
    };
    known(minutes, hit, next_week(hit.resets, now), now)
}

/// A week resets at the same hour every week: the one recorded, carried on
/// by whole weeks to the first after `now`. Worked out in `i128`, where no
/// recorded reset can overflow it; the result lies within a week of `now`.
fn next_week(recorded: i64, now: i64) -> i64 {
    let (recorded, now128, week) = (i128::from(recorded), i128::from(now), i128::from(WEEK));
    let behind = (now128 - recorded).max(0);
    let carried = recorded + (behind + week - 1) / week * week;
    let carried = if carried <= now128 {
        carried + week
    } else {
        carried
    };
    i64::try_from(carried).unwrap_or(i64::MAX)
}

/// A window whose reset is known, reached while the hit that said so holds.
fn known(minutes: &BTreeMap<i64, u64>, hit: &Hit, resets: i64, now: i64) -> Window {
    Window {
        used: used(minutes, resets.saturating_sub(hit.kind.length()), now),
        resets: Some(resets),
        reached: hit.reached && hit.resets > now,
        ..Window::default()
    }
}

fn latest(hits: &[Hit], kind: Kind) -> Option<&Hit> {
    hits.iter()
        .filter(|hit| hit.kind == kind)
        .max_by_key(|hit| hit.at)
}

/// The tokens from `from` to `to`, both kept; none when the window has not
/// begun by `to`, as when a recorded reset lies past a window's length.
fn used(minutes: &BTreeMap<i64, u64>, from: i64, to: i64) -> u64 {
    if from > to {
        return 0;
    }
    minutes
        .range(from..=to)
        .fold(0, |sum, (_, tokens)| sum.saturating_add(*tokens))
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
                reached: false,
                ..Default::default()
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
                reached: true,
                cap: Some(20),
                reported: None,
            }
        );
        let warned = hit(Kind::FiveHours, 60, 2 * HOUR, false);
        assert!(!limits(&spent, &[warned], NOW).five_hours.reached);
        let over = hit(Kind::FiveHours, 6 * HOUR, -HOUR, true);
        let window = limits(&spent, &[over], NOW).five_hours;
        assert_eq!(
            (window.resets, window.used, window.reached),
            (None, 0, false),
            "what came before the reset is not counted again"
        );
        let older = hit(Kind::FiveHours, 2 * HOUR, 3 * HOUR, true);
        let newer = hit(Kind::FiveHours, HOUR, HOUR, false);
        let window = limits(&spent, &[newer, older], NOW).five_hours;
        assert_eq!((window.resets, window.reached), (Some(NOW + HOUR), false));
    }

    #[test]
    fn after_a_named_reset_the_next_block_begins_with_the_first_message_from_it() {
        // Blocked until an hour ago; its block would have begun 4 h ago.
        let spent = minutes(&[(4 * HOUR, 30), (2 * HOUR, 20), (HOUR - 60, 7), (60, 3)]);
        let over = hit(Kind::FiveHours, 2 * HOUR, -HOUR, true);
        let window = limits(&spent, &[over], NOW).five_hours;
        assert_eq!(
            (window.resets, window.used, window.reached),
            (Some(NOW - HOUR + 60 + FIVE_HOURS), 10, false)
        );
        let at_reset = minutes(&[(2 * HOUR, 20), (HOUR, 4)]);
        let window = limits(&at_reset, &[over], NOW).five_hours;
        assert_eq!(
            (window.resets, window.used),
            (Some(NOW - HOUR + FIVE_HOURS), 4),
            "a message at the reset itself begins the block"
        );
        let long_after = minutes(&[(7 * HOUR, 5), (6 * HOUR, 6), (HOUR, 2)]);
        let old = hit(Kind::FiveHours, 8 * HOUR, -7 * HOUR, true);
        let window = limits(&long_after, &[old], NOW).five_hours;
        assert_eq!(
            (window.resets, window.used),
            (Some(NOW - HOUR + FIVE_HOURS), 2),
            "blocks follow one another from the reset"
        );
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
                reached: false,
                ..Default::default()
            }
        );
        let refused = hit(Kind::Week, HOUR, 24 * HOUR, true);
        let window = limits(&spent, &[refused], NOW).week;
        assert_eq!(
            window,
            Window {
                used: 15,
                resets: Some(NOW + 24 * HOUR),
                reached: true,
                cap: Some(15),
                reported: None,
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
    fn huge_tokens_and_resets_saturate_instead_of_overflowing() {
        let spent = minutes(&[(HOUR, u64::MAX), (2 * HOUR, u64::MAX), (3 * HOUR, 1)]);
        assert_eq!(limits(&spent, &[], NOW).five_hours.used, u64::MAX);
        assert_eq!(limits(&spent, &[], NOW).week.used, u64::MAX);
        let edge = BTreeMap::from([(i64::MAX - 60, 1)]);
        assert_eq!(five_hours(&edge, &[], i64::MAX - 1).resets, Some(i64::MAX));
        assert_eq!(week(&edge, &[], i64::MIN).used, 0);
        for (kind, resets) in [
            (Kind::FiveHours, i64::MAX),
            (Kind::Week, i64::MAX),
            (Kind::Week, i64::MIN),
            (Kind::Week, i64::MIN + 1),
        ] {
            let far = Hit {
                kind,
                at: NOW - HOUR,
                resets,
                reached: true,
            };
            let window = match kind {
                Kind::FiveHours => limits(&spent, &[far], NOW).five_hours,
                Kind::Week => limits(&spent, &[far], NOW).week,
            };
            let at = window.resets.unwrap();
            match resets > NOW {
                true => assert_eq!((at, window.used), (resets, 0), "{resets}"),
                false => assert!(at > NOW && at <= NOW + WEEK, "{resets}: {at}"),
            }
        }
        assert_eq!(next_week(NOW, i64::MAX), i64::MAX);
    }

    #[test]
    fn windows_are_named_as_claude_names_them() {
        assert_eq!(Kind::named("five_hour"), Some(Kind::FiveHours));
        for week in ["seven_day", "seven_day_opus", "seven_day_sonnet"] {
            assert_eq!(Kind::named(week), Some(Kind::Week));
        }
        assert_eq!(Kind::named("overage"), None);
    }

    #[test]
    fn the_cap_is_what_the_window_held_when_the_account_was_last_refused() {
        // Refused 3 h ago with 100 in a five hours that ran 4 h to 1 h back.
        let spent = minutes(&[
            (4 * HOUR, 9),
            (3 * HOUR + 1, 60),
            (3 * HOUR, 40),
            (2 * HOUR, 7),
        ]);
        let old = hit(Kind::FiveHours, 3 * HOUR, 2 * HOUR - 1, true);
        let warned = hit(Kind::FiveHours, 60, 4 * HOUR, false);
        let found = limits(&spent, &[old, warned], NOW);
        assert_eq!(found.five_hours.cap, Some(100), "a warning is no refusal");
        assert_eq!(found.week.cap, None, "the week was never refused");
        assert_eq!(limits(&spent, &[warned], NOW).five_hours.cap, None);
        let nothing = hit(Kind::FiveHours, HOUR, HOUR, true);
        assert_eq!(
            limits(&BTreeMap::new(), &[nothing], NOW).five_hours.cap,
            None
        );
    }

    #[test]
    fn a_share_is_known_only_with_a_cap_or_a_refusal() {
        let window = |used, cap, reached| Window {
            used,
            cap,
            reached,
            ..Window::default()
        };
        assert_eq!(window(62, Some(100), false).percent(), Some(62));
        assert_eq!(window(150, Some(100), false).percent(), Some(100));
        assert_eq!(window(5, None, false).percent(), None);
        assert_eq!(window(5, Some(0), false).percent(), None);
        assert_eq!(window(5, None, true).percent(), Some(100));
        assert_eq!(window(u64::MAX, Some(1), false).percent(), Some(100));
    }

    #[test]
    fn what_anthropic_said_is_the_share_over_any_estimate() {
        let said = |reported, reached| Window {
            used: 5,
            cap: Some(10),
            reached,
            reported: Some(reported),
            ..Window::default()
        };
        assert_eq!(said(35, false).percent(), Some(35), "not the cap's 50");
        assert_eq!(said(35, true).percent(), Some(35), "nor a refusal's 100");
        assert_eq!(said(0, false).percent(), Some(0));
        assert_eq!(said(250, false).percent(), Some(100));
        let both = Limits {
            five_hours: said(1, false),
            week: said(2, false),
            observed: None,
        };
        assert!(both.is_reported());
        let one = Limits {
            week: Window::default(),
            ..both
        };
        assert!(!one.is_reported());
        assert!(!Limits::default().is_reported());
    }
}
