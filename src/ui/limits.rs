//! A Claude account's five hours and week in a line: how much its profile
//! used of each and when each resets. Claude does not publish what a plan
//! holds, so the tokens are a count, never a share, and said to be one.

use std::time::{Duration, SystemTime};

use super::ago;
use crate::core::limits::{Limits, Window};
use crate::core::{usage::Usage, utc};

pub const LABEL: &str = "Limits";
/// Said once after both windows.
const COUNTED: &str = "tokens counted from its transcripts";

/// `5 h 1.2M tokens, resets in 2 h · week 8.4M, reset not known`, with what
/// the counts are.
pub fn said(limits: &Limits, now: SystemTime) -> String {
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
        Usage::Unavailable => "no local usage data".into(),
        Usage::Activity { recent_files } => {
            format!("quota unavailable · {recent_files} session files active in 7 days")
        }
        Usage::Reported { observed, windows } => {
            let descriptions: Vec<_> = windows
                .iter()
                .map(|w| {
                    let name = match w.minutes {
                        Some(n) if n > 0 && n % 1440 == 0 => format!("{}d", n / 1440),
                        Some(n) if n > 0 && n % 60 == 0 => format!("{}h", n / 60),
                        Some(n) => format!("{n}m"),
                        None => w.name.into(),
                    };
                    let reset = w
                        .resets
                        .filter(|n| *n < 253402300800)
                        .map(|n| utc::written(SystemTime::UNIX_EPOCH + Duration::from_secs(n)));
                    format!(
                        "{name} {}% used, reset {}",
                        w.percent,
                        reset.as_deref().unwrap_or("unknown")
                    )
                })
                .collect();
            format!("{} · observed {observed}", descriptions.join(" · "))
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
    fn tokens_are_said_in_the_unit_that_reads() {
        assert_eq!(tokens(999), "999 tokens");
        assert_eq!(tokens(12_345), "12k tokens");
        assert_eq!(tokens(1_000_000), "1.0M tokens");
    }
}
