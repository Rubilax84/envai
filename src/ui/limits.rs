//! A Claude account's five hours and week in a line: how much its profile
//! used of each and when each resets. Where Anthropic told the share, the
//! share is said; else Claude does not publish what a plan holds, so the
//! tokens are a count, never a share, and said to be one.

use std::time::{Duration, SystemTime};

use super::ago;
use crate::core::limits::{Limits, Window};
use crate::core::{text::printable, usage::Usage, utc};

pub const LABEL: &str = "Limits";
/// Said once after both windows.
const COUNTED: &str = "tokens counted from its transcripts";
const TOLD: &str = "as Anthropic counts it";
/// What was told within this needs no age.
const JUST_NOW: Duration = Duration::from_secs(60);

/// `5 h 1.2M tokens, resets in 2 h · week 8.4M, reset not known`, with what
/// the counts are.
pub fn said(limits: &Limits, now: SystemTime) -> String {
    if limits.is_reported() {
        return shares(limits, now);
    }
    // A five hours with no reset has no message in it; a week has its count.
    let five = window("5 h", &limits.five_hours, now, |_| {
        "5 h: no message in it".into()
    });
    let week = window("week", &limits.week, now, |week| {
        format!("week {}, reset not known", tokens(week.used))
    });
    format!("{five} · {week} ({COUNTED})")
}

fn window(
    name: &str,
    window: &Window,
    now: SystemTime,
    unknown: impl Fn(&Window) -> String,
) -> String {
    let resets = resets_in(window, now);
    match (window.reached, resets) {
        (true, Some(resets)) => format!("{name} reached, {resets}"),
        (true, None) => format!("{name} reached"),
        (false, Some(resets)) => format!("{name} {}, {resets}", tokens(window.used)),
        (false, None) => unknown(window),
    }
}

/// `5 h 35%, resets in 2 h · week reached, resets in 5 d`, as Anthropic
/// told it.
fn shares(limits: &Limits, now: SystemTime) -> String {
    let share = |name: &str, window: &Window| {
        let state = match window.reached {
            true => format!("{name} reached"),
            false => format!("{name} {}%", window.percent().unwrap_or_default()),
        };
        match resets_in(window, now) {
            Some(resets) => format!("{state}, {resets}"),
            None => state,
        }
    };
    let five = share("5 h", &limits.five_hours);
    let week = share("week", &limits.week);
    match age(limits, now) {
        Some(age) => format!("{five} · {week} ({TOLD}, {age})"),
        None => format!("{five} · {week} ({TOLD})"),
    }
}

/// `4 min ago`: how old Anthropic's count is; none for one just told and
/// for an estimate, which is of now.
pub fn age(limits: &Limits, now: SystemTime) -> Option<String> {
    let at = u64::try_from(limits.observed?).ok()?;
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(at);
    let is_old = now.duration_since(at).is_ok_and(|age| age >= JUST_NOW);
    is_old.then(|| format!("{} ago", ago::since(at, now)))
}

/// `resets in 2 h`, where the window says when.
pub fn resets_in(window: &Window, now: SystemTime) -> Option<String> {
    window.resets.map(|at| {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(at.max(0).unsigned_abs());
        format!("resets in {}", ago::since(now, at))
    })
}

/// `999`, `12k`, `1.2M` tokens.
pub fn tokens(count: u64) -> String {
    match count {
        0..1_000 => format!("{count} tokens"),
        1_000..1_000_000 => format!("{}k tokens", count / 1_000),
        _ => format!("{:.1}M tokens", count as f64 / 1_000_000.0),
    }
}

pub fn describe(usage: &Usage, now: SystemTime) -> String {
    match usage {
        Usage::Estimated { windows } => format!("estimate · {}", said(windows, now)),
        Usage::Server { windows } => said(windows, now),
        Usage::Unavailable => "no local usage data".into(),
        Usage::Activity { recent_files } => {
            format!("quota unavailable · {recent_files} session files active in 7 days")
        }
        Usage::Reported { observed, windows } => {
            let descriptions: Vec<_> = windows
                .iter()
                .map(|w| {
                    let length = match w.minutes {
                        Some(n) if n > 0 && n % 1440 == 0 => format!("{}d", n / 1440),
                        Some(n) if n > 0 && n % 60 == 0 => format!("{}h", n / 60),
                        Some(n) => format!("{n}m"),
                        None => w.name.to_string(),
                    };
                    let name = match &w.group {
                        Some(group) => format!("{group} {length}"),
                        None => length,
                    };
                    if w.is_untouched() {
                        return format!("{name} 0% used");
                    }
                    let reset = w.resets.and_then(utc::moment).map(utc::written);
                    format!(
                        "{name} {}% used, reset {}",
                        w.used(),
                        reset.as_deref().unwrap_or("unknown")
                    )
                })
                .collect();
            format!(
                "{} · observed {observed}",
                printable(&descriptions.join(" · "))
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_796_000_000;

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(NOW)
    }

    fn at(secs_from_now: i64) -> Option<i64> {
        Some(NOW as i64 + secs_from_now)
    }

    #[test]
    fn both_windows_are_said_with_their_resets_and_what_the_counts_are() {
        let limits = Limits {
            five_hours: Window {
                used: 1_250_000,
                resets: at(2 * 3600 + 600),
                reached: false,
                ..Default::default()
            },
            week: Window {
                used: 8_400_000,
                resets: None,
                reached: false,
                ..Default::default()
            },
            observed: None,
        };
        assert_eq!(
            said(&limits, now()),
            "5 h 1.2M tokens, resets in 2\u{a0}h 10\u{a0}min · week 8.4M tokens, reset not known (tokens counted from its transcripts)"
        );
    }

    #[test]
    fn a_reached_window_says_so_and_an_empty_five_hours_has_nothing_to_reset() {
        let limits = Limits {
            five_hours: Window::default(),
            week: Window {
                used: 5,
                resets: at(86_400),
                reached: true,
                ..Default::default()
            },
            observed: None,
        };
        assert_eq!(
            said(&limits, now()),
            "5 h: no message in it · week reached, resets in 1\u{a0}d (tokens counted from its transcripts)"
        );
        let reached = Window {
            used: 0,
            resets: None,
            reached: true,
            ..Default::default()
        };
        assert_eq!(
            window("5 h", &reached, now(), |_| "x".into()),
            "5 h reached"
        );
    }

    #[test]
    fn what_anthropic_told_is_said_as_shares_and_said_to_be_its_count() {
        let told = |reported, resets| Window {
            used: 9_000_000,
            resets,
            reached: reported >= 100,
            reported: Some(reported),
            ..Default::default()
        };
        let limits = Limits {
            five_hours: told(35, at(2 * 3600 + 600)),
            week: told(100, None),
            observed: None,
        };
        assert_eq!(
            said(&limits, now()),
            "5 h 35%, resets in 2\u{a0}h 10\u{a0}min · week reached (as Anthropic counts it)"
        );
        assert_eq!(
            describe(&Usage::Server { windows: limits }, now()),
            said(&limits, now()),
            "not called an estimate"
        );
        let half = Limits {
            week: Window::default(),
            ..limits
        };
        assert!(
            said(&half, now()).ends_with("(tokens counted from its transcripts)"),
            "half a told answer is not one"
        );
        assert!(describe(&Usage::Estimated { windows: half }, now()).starts_with("estimate · "));
    }

    #[test]
    fn the_age_of_what_was_told_is_said_once_it_is_a_minute() {
        let age = |secs: Option<i64>| {
            let observed = secs.and_then(|secs| at(-secs));
            let limits = Limits {
                observed,
                ..Limits::default()
            };
            super::age(&limits, now())
        };
        assert_eq!(age(None), None, "an estimate is of now");
        assert_eq!(age(Some(59)), None);
        assert_eq!(age(Some(60)).as_deref(), Some("1\u{a0}min ago"));
        assert_eq!(age(Some(-60)), None, "a clock set back");
        assert_eq!(age(Some(NOW as i64 + 1)), None, "before 1970");
        let share = |reported| Window {
            reported: Some(reported),
            ..Window::default()
        };
        let limits = Limits {
            five_hours: share(35),
            week: share(50),
            observed: at(-240),
        };
        assert_eq!(
            said(&limits, now()),
            "5 h 35% · week 50% (as Anthropic counts it, 4\u{a0}min ago)"
        );
    }

    #[test]
    fn a_told_share_is_said_exactly_and_never_past_empty_or_full() {
        use crate::core::usage::Reported;
        for (percent, said) in [(42.5, "42.5"), (100.0, "100"), (150.0, "100"), (-5.0, "0")] {
            let window = Reported {
                group: None,
                name: "week".into(),
                percent,
                minutes: Some(10_080),
                resets: None,
            };
            let usage = Usage::Reported {
                observed: "just now".into(),
                windows: vec![window],
            };
            assert_eq!(
                describe(&usage, now()),
                format!("7d {said}% used, reset unknown · observed just now")
            );
        }
    }

    #[test]
    fn a_reset_no_calendar_has_is_said_to_be_unknown() {
        use crate::core::usage::Reported;
        let resets = [
            (Some(NOW), "2026-11-30T00:53:20"),
            (Some(253_402_300_799), "9999-12-31T23:59:59"),
            (Some(253_402_300_800), "unknown"),
            (Some(u64::MAX), "unknown"),
            (None, "unknown"),
        ];
        for (resets, told) in resets {
            let window = Reported {
                group: None,
                name: "week".into(),
                percent: 7.0,
                minutes: Some(10_080),
                resets,
            };
            let usage = Usage::Reported {
                observed: "just now".into(),
                windows: vec![window],
            };
            assert_eq!(
                describe(&usage, now()),
                format!("7d 7% used, reset {told} · observed just now")
            );
        }
    }

    #[test]
    fn tokens_are_said_in_the_unit_that_reads() {
        assert_eq!(tokens(999), "999 tokens");
        assert_eq!(tokens(12_345), "12k tokens");
        assert_eq!(tokens(1_000_000), "1.0M tokens");
    }
}
