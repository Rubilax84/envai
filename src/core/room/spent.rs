//! Whether nothing is left of an agent's usage limit, by what is known of it.
//! Calling such an agent would only cost the room a turn. Where nothing is
//! known, or what is known is out of date, the agent is taken to have some.

use std::collections::BTreeMap;

use crate::core::limits::{Limits, Window};
use crate::core::usage::{Reported, Usage};

/// When the agent may be called again, in seconds of the Unix time; none
/// where it may be called at `now`.
pub fn spent_until(usage: &Usage, now: i64) -> Option<i64> {
    if usage.outdated_at(now) {
        return None;
    }
    match usage {
        Usage::Estimated { windows } | Usage::Server { windows } => of_claude(windows),
        Usage::Reported { windows, .. } => of_groups(windows),
        Usage::Activity { .. } | Usage::Unavailable => None,
    }
}

/// Only where the account said that the limit is reached: a share worked out
/// from the transcripts is a guess.
fn of_claude(limits: &Limits) -> Option<i64> {
    let resets = |window: &Window| window.reached.then_some(window.resets?);
    resets(&limits.five_hours).max(resets(&limits.week))
}

/// One window spent spends its group, until the last such window resets. The
/// agent goes on while any group is left, as envai does not know its model.
fn of_groups(windows: &[Reported]) -> Option<i64> {
    let mut groups: BTreeMap<Option<&str>, Option<i64>> = BTreeMap::new();
    for window in windows {
        let group = groups.entry(window.group.as_deref()).or_default();
        *group = (*group).max(resets_spent(window));
    }
    let spent: Option<Vec<i64>> = groups.into_values().collect();
    spent?.into_iter().min()
}

fn resets_spent(window: &Reported) -> Option<i64> {
    let resets = i64::try_from(window.resets?).ok()?;
    (window.percent >= 100.0).then_some(resets)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_000;

    fn window(group: Option<&str>, percent: f64, resets: Option<u64>) -> Reported {
        Reported {
            group: group.map(Into::into),
            name: "w".into(),
            percent,
            minutes: None,
            resets,
        }
    }

    fn told(windows: Vec<Reported>) -> Option<i64> {
        let observed = String::new();
        spent_until(&Usage::Reported { observed, windows }, NOW)
    }

    fn claude(reached: bool, resets: Option<i64>) -> Window {
        Window {
            reached,
            resets,
            ..Window::default()
        }
    }

    #[test]
    fn a_window_is_spent_at_the_whole_of_it_and_until_its_reset() {
        let one = |percent, resets| told(vec![window(None, percent, resets)]);
        assert_eq!(one(100.0, Some(1_001)), Some(1_001));
        assert_eq!(one(99.9, Some(1_001)), None);
        assert_eq!(one(100.0, Some(1_000)), None, "reset by now");
        assert_eq!(one(100.0, None), None, "no reset known");
        assert_eq!(one(100.0, Some(u64::MAX)), None, "beyond any clock");
    }

    #[test]
    fn of_two_spent_windows_the_later_reset_counts() {
        let two = |first, second| {
            told(vec![
                window(None, first, Some(2_000)),
                window(None, second, Some(3_000)),
            ])
        };
        assert_eq!(two(100.0, 100.0), Some(3_000));
        assert_eq!(two(100.0, 5.0), Some(2_000), "one is enough");
        assert_eq!(two(5.0, 5.0), None);
    }

    #[test]
    fn an_agent_with_several_groups_is_spent_only_when_all_are() {
        let groups = |other| {
            told(vec![
                window(Some("Gemini"), 100.0, Some(5_000)),
                window(Some("Gemini"), 20.0, Some(9_000)),
                window(Some("Claude"), other, Some(4_000)),
            ])
        };
        assert_eq!(groups(99.0), None);
        assert_eq!(groups(100.0), Some(4_000), "the first to be free again");
        assert_eq!(told(vec![]), None);
    }

    #[test]
    fn claude_is_spent_where_its_account_said_so() {
        let limits = |five_hours, week| Limits {
            five_hours,
            week,
            observed: None,
        };
        let reached = claude(true, Some(2_000));
        let week = claude(true, Some(3_000));
        let free = claude(false, Some(4_000));
        for (limits, until) in [
            (limits(reached, free), Some(2_000)),
            (limits(free, week), Some(3_000)),
            (limits(reached, week), Some(3_000)),
            (limits(free, free), None),
            (limits(claude(true, None), free), None),
            (limits(claude(true, Some(NOW)), week), None),
        ] {
            let windows = limits;
            assert_eq!(spent_until(&Usage::Server { windows }, NOW), until);
            assert_eq!(spent_until(&Usage::Estimated { windows }, NOW), until);
        }
        // All that the last refusal allowed is used, by envai's own count.
        let mut windows = limits(free, free);
        (windows.five_hours.used, windows.five_hours.cap) = (10, Some(10));
        assert_eq!(windows.five_hours.percent(), Some(100));
        assert_eq!(spent_until(&Usage::Estimated { windows }, NOW), None);
    }

    #[test]
    fn an_agent_nothing_is_known_of_is_not_spent() {
        assert_eq!(spent_until(&Usage::Unavailable, NOW), None);
        let activity = Usage::Activity { recent_files: 3 };
        assert_eq!(spent_until(&activity, NOW), None);
    }
}
