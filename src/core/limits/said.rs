//! What Claude Code's `/usage` prints, read. It is text for people:
//!
//! ```text
//! Current session: 19% used · 1h 28m of 5h · resets Dec 27 at 8:40pm (UTC)
//! Current week (all models): 57% used · day 6 of 7 · resets Dec 29 at 11am (UTC)
//! ```
//!
//! so only what is written exactly so is taken, and whatever is not is left
//! unknown rather than guessed. What else it prints (the week of one model,
//! what the person used it for) is passed over.

use super::windows::{FIVE_HOURS, Limits, WEEK, Window};
use crate::core::utc;

const FIVE_HOURS_LINE: &str = "Current session: ";
const WEEK_LINE: &str = "Current week (all models): ";
const BETWEEN: &str = " · ";
const USED: &str = "% used";
const RESETS: &str = "resets ";
/// Claude Code is started with this zone, so a reset in another one is not
/// what was asked for.
const ZONE: &str = " (UTC)";
/// How far a reset may lie behind or past its window and still be believed.
const SLACK: i64 = 24 * 60 * 60;

/// Both windows at `now`, or none: half an answer is not the account's word
/// on it.
pub(super) fn limits(text: &str, now: i64) -> Option<Limits> {
    Some(Limits {
        five_hours: window(text, FIVE_HOURS_LINE, now, FIVE_HOURS)?,
        week: window(text, WEEK_LINE, now, WEEK)?,
        observed: None,
    })
}

/// The window told on the one line that starts with `named`.
fn window(text: &str, named: &str, now: i64, length: i64) -> Option<Window> {
    let mut lines = text.lines().filter_map(|line| line.strip_prefix(named));
    let mut parts = lines.next()?.trim_end().split(BETWEEN);
    if lines.next().is_some() {
        return None;
    }
    let share = share(parts.next()?)?;
    let resets = parts.find_map(|part| part.strip_prefix(RESETS));
    Some(Window {
        resets: resets.and_then(|at| moment(at, now, length)),
        reached: share == 100,
        reported: Some(share),
        ..Window::default()
    })
}

/// `19% used`; there is no share past full.
fn share(text: &str) -> Option<u8> {
    let share = number(text.strip_suffix(USED)?)?;
    u8::try_from(share.min(100)).ok()
}

/// `Dec 27 at 8:40pm (UTC)` in seconds of the Unix time; some systems write
/// `Dec 27, 8:40pm`. The year may be said where it is another one, `Jan 2,
/// 2027 at 1pm`: unsaid, it is the one that brings the reset within reach of
/// a window this long.
fn moment(text: &str, now: i64, length: i64) -> Option<i64> {
    let text = text.strip_suffix(ZONE)?;
    let (date, time) = text.split_once(" at ").or_else(|| text.rsplit_once(", "))?;
    let time = clock(time)?;
    let (day, said) = match date.split_once(", ") {
        Some((day, year)) => (day, Some(number(year)?)),
        None => (date, None),
    };
    let (month, day) = day.split_once(' ')?;
    let (month, day) = (utc::month_named(month)?, number(day)?);
    let years = match said {
        Some(year) => year..=year,
        None => {
            let this = year_of(now)?;
            this.saturating_sub(1)..=this + 1
        }
    };
    years
        .filter_map(|year| utc::parse(&format!("{year:04}-{month:02}-{day:02}T{time}:00Z")))
        .map(utc::unix_seconds)
        .find(|at| (now - SLACK..=now + length + SLACK).contains(at))
}

fn year_of(now: i64) -> Option<u64> {
    let now = utc::moment(u64::try_from(now).ok()?)?;
    number(utc::written(now).split('-').next()?)
}

/// `8:40pm` or `11am` as `20:40` and `11:00`; `utc::parse` looks at the
/// minutes.
fn clock(text: &str) -> Option<String> {
    let (time, half) = match text.strip_suffix("am") {
        Some(time) => (time, 0),
        None => (text.strip_suffix("pm")?, 12),
    };
    let (hour, minute) = time.split_once(':').unwrap_or((time, "00"));
    let (hour, minute) = (number(hour)?, number(minute)?);
    let on_a_clock = (1..=12).contains(&hour);
    on_a_clock.then(|| format!("{:02}:{minute:02}", hour % 12 + half))
}

/// Digits alone: no sign, no point, no blank.
fn number(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-27T17:15:00Z.
    const NOW: i64 = 1_798_391_700;

    fn at(text: &str) -> i64 {
        utc::unix_seconds(utc::parse(text).unwrap())
    }

    const PRINTED: &str = "\
You are currently using your subscription to power your Claude Code usage

Current session: 12% used · 1h 35m of 5h · resets Dec 27 at 8:40pm (UTC)
Current week (all models): 34% used · day 6 of 7 · resets Dec 29 at 11am (UTC)
Current week (Fable): 56% used · resets Dec 29 at 11am (UTC)

What's contributing to your usage?
Last 24h · 100 requests · 3 sessions
  78%  Start fresh when you switch tasks · run /clear
";

    #[test]
    fn the_two_windows_are_read_from_among_what_else_is_printed() {
        let window = |share, resets| Window {
            reported: Some(share),
            resets: Some(at(resets)),
            ..Window::default()
        };
        let told = limits(PRINTED, NOW).unwrap();
        assert_eq!(
            told,
            Limits {
                five_hours: window(12, "2026-12-27T20:40:00Z"),
                week: window(34, "2026-12-29T11:00:00Z"),
                observed: None,
            }
        );
        let bare = "Current session: 12% used · resets Dec 27 at 8:40pm (UTC)\r
Current week (all models): 34% used · resets Dec 29 at 11am (UTC)\r";
        assert_eq!(limits(bare, NOW), Some(told), "with no more than that");
    }

    #[test]
    fn half_an_answer_or_one_told_twice_is_none() {
        let without = |line: &str| {
            let lines = PRINTED.lines().filter(|it| !it.starts_with(line));
            limits(&lines.collect::<Vec<_>>().join("\n"), NOW)
        };
        assert!(without("Current week (Fable)").is_some());
        assert_eq!(without("Current session"), None);
        assert_eq!(without("Current week (all"), None);
        assert_eq!(limits(&PRINTED.repeat(2), NOW), None);
        let by_key = "Estimated cost:        $0.0000\nUsage:   0 input, 0 output";
        assert_eq!(limits(by_key, NOW), None, "a login by a key has none");
        assert_eq!(limits("", NOW), None);
    }

    #[test]
    fn a_share_is_whole_digits_and_never_past_full() {
        let said = |share: &str| {
            let line = format!("{FIVE_HOURS_LINE}{share} · resets Dec 27 at 8pm (UTC)");
            window(&line, FIVE_HOURS_LINE, NOW, FIVE_HOURS)
                .map(|window| (window.reported.unwrap(), window.reached))
        };
        assert_eq!(said("0% used"), Some((0, false)));
        assert_eq!(said("99% used"), Some((99, false)));
        assert_eq!(said("100% used"), Some((100, true)));
        assert_eq!(said("130% used"), Some((100, true)));
        for other in [
            "",
            "% used",
            "12%",
            "12% left",
            "-3% used",
            "<1% used",
            "1.5% used",
            "12 % used",
            "99999999999999999999% used",
        ] {
            assert_eq!(said(other), None, "{other}");
        }
    }

    #[test]
    fn a_window_that_names_no_reset_or_one_not_understood_keeps_its_share() {
        for rest in [
            "",
            " · resets soon",
            " · resets Dec 27 at 8pm (Europe/Kiev)",
        ] {
            let line = format!("{FIVE_HOURS_LINE}7% used{rest}");
            let window = window(&line, FIVE_HOURS_LINE, NOW, FIVE_HOURS).unwrap();
            assert_eq!((window.reported, window.resets), (Some(7), None), "{rest}");
        }
    }

    #[test]
    fn a_reset_is_read_in_universal_time_alone_and_only_as_it_is_written() {
        let said = |text: &str| moment(text, NOW, WEEK);
        let told = |text: &str| Some(at(text));
        assert_eq!(said("Dec 29 at 11am (UTC)"), told("2026-12-29T11:00:00Z"));
        assert_eq!(said("Dec 29, 11:05am (UTC)"), told("2026-12-29T11:05:00Z"));
        assert_eq!(said("Dec 28 at 12am (UTC)"), told("2026-12-28T00:00:00Z"));
        assert_eq!(
            said("Dec 28 at 12:30pm (UTC)"),
            told("2026-12-28T12:30:00Z")
        );
        for other in [
            "Dec 29 at 11am",
            "Dec 29 at 11am (Europe/Kiev)",
            "Dec 29 at 11am (GMT+2)",
            "Dec 29 (UTC)",
            "11am (UTC)",
            "Dec 29 at 11 (UTC)",
            "Dec 29 at 23:00 (UTC)",
            "Dec 29 at 0am (UTC)",
            "Dec 29 at 13pm (UTC)",
            "Dec 29 at 11:60am (UTC)",
            "Dec 29 at 11:am (UTC)",
            "Dec at 11am (UTC)",
            "December 29 at 11am (UTC)",
            "29 Dec at 11am (UTC)",
            "Dec 32 at 11am (UTC)",
            "Dec 29, soon at 11am (UTC)",
        ] {
            assert_eq!(said(other), None, "{other}");
        }
    }

    #[test]
    fn the_year_unsaid_is_the_one_that_brings_the_reset_near() {
        let eve = at("2026-12-31T23:00:00Z");
        let said = |text: &str, now| moment(text, now, WEEK);
        let new_year = Some(at("2027-01-02T13:00:00Z"));
        assert_eq!(said("Jan 2 at 1pm (UTC)", eve), new_year);
        assert_eq!(said("Jan 2, 2027 at 1pm (UTC)", eve), new_year);
        assert_eq!(said("Jan 2, 2027, 1pm (UTC)", eve), new_year);
        assert_eq!(said("Jan 2, 2026 at 1pm (UTC)", eve), None, "long past");
        let after = at("2027-01-01T00:01:00Z");
        let passed = Some(at("2026-12-31T23:59:00Z"));
        assert_eq!(said("Dec 31 at 11:59pm (UTC)", after), passed);
        let leap = at("2028-02-28T12:00:00Z");
        let day = Some(at("2028-02-29T13:00:00Z"));
        assert_eq!(said("Feb 29 at 1pm (UTC)", leap), day);
    }

    #[test]
    fn a_reset_no_window_so_long_can_have_is_not_believed() {
        let within = |text: &str, length| moment(text, NOW, length).is_some();
        assert!(within("Dec 28 at 10pm (UTC)", FIVE_HOURS));
        assert!(!within("Dec 28 at 11pm (UTC)", FIVE_HOURS));
        assert!(within("Dec 28 at 11pm (UTC)", WEEK));
        assert!(within("Jan 4 at 5pm (UTC)", WEEK));
        assert!(!within("Jan 4 at 6pm (UTC)", WEEK));
        assert!(within("Dec 26 at 6pm (UTC)", WEEK));
        assert!(!within("Dec 26 at 5pm (UTC)", WEEK));
        assert_eq!(moment("Dec 29 at 11am (UTC)", -1, WEEK), None);
    }
}
