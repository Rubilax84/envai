//! How long something takes or took, in the words of a person.

use std::time::{Duration, SystemTime};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// Between a number and its unit: a narrow panel wraps "1 d 9 h" between
/// the two amounts, never between 9 and h.
const GLUE: char = '\u{a0}';

/// From then till now. A clock that was set back makes it nothing.
pub fn since(then: SystemTime, now: SystemTime) -> String {
    let passed = now.duration_since(then).unwrap_or_default();
    match passed.as_secs() {
        secs if secs < MINUTE => "under a minute".into(),
        secs if secs < HOUR => amount(secs / MINUTE, "min"),
        secs if secs < DAY => both(secs / HOUR, "h", secs % HOUR / MINUTE, "min"),
        secs => both(secs / DAY, "d", secs % DAY / HOUR, "h"),
    }
}

/// Since milliseconds of the Unix time.
pub fn since_millis(then: u64, now: SystemTime) -> String {
    since(SystemTime::UNIX_EPOCH + Duration::from_millis(then), now)
}

fn both(big: u64, of_big: &str, small: u64, of_small: &str) -> String {
    match small {
        0 => amount(big, of_big),
        small => format!("{} {}", amount(big, of_big), amount(small, of_small)),
    }
}

fn amount(count: u64, unit: &str) -> String {
    format!("{count}{GLUE}{unit}")
}

/// One amount for a table: `now`, `5 min`, `4 h`, `2 d`.
pub fn short(then: SystemTime, now: SystemTime) -> String {
    let passed = now.duration_since(then).unwrap_or_default().as_secs();
    match passed {
        secs if secs < MINUTE => "now".into(),
        secs if secs < HOUR => amount(secs / MINUTE, "min"),
        secs if secs < DAY => amount(secs / HOUR, "h"),
        secs if secs < OLDEST_DAYS * DAY => amount(secs / DAY, "d"),
        _ => format!("{}+\u{a0}d", OLDEST_DAYS - 1),
    }
}

/// A single amount for the last message in a room.
pub fn last_message(at: Option<u64>, now: SystemTime) -> String {
    let Some(at) = at else {
        return "no messages".into();
    };
    let then = SystemTime::UNIX_EPOCH
        .checked_add(Duration::from_secs(at))
        .unwrap_or(now);
    let age = short(then, now);
    if age == "now" {
        age
    } else {
        format!("{} ago", age.replace(GLUE, " "))
    }
}

/// How long a piece of work took: `180 ms`, `2.4 s`, `4 min 5 s`. Plain
/// spaces, as it goes in a log line too.
pub fn took(took: Duration) -> String {
    let millis = took.as_millis();
    match took.as_secs() {
        0 => format!("{millis} ms"),
        secs if secs < MINUTE => format!("{:.1} s", took.as_secs_f64()),
        secs => match secs % MINUTE {
            0 => format!("{} min", secs / MINUTE),
            rest => format!("{} min {rest} s", secs / MINUTE),
        },
    }
}

/// A table's column holds two figures of days; past them it says so.
const OLDEST_DAYS: u64 = 100;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_work_took_is_said_in_its_own_unit() {
        let ms = Duration::from_millis;
        assert_eq!(took(ms(0)), "0 ms");
        assert_eq!(took(ms(180)), "180 ms");
        assert_eq!(took(ms(999)), "999 ms");
        assert_eq!(took(ms(1000)), "1.0 s");
        assert_eq!(took(ms(2449)), "2.4 s");
        assert_eq!(took(ms(59_900)), "59.9 s");
        assert_eq!(took(Duration::from_secs(60)), "1 min");
        assert_eq!(took(Duration::from_secs(245)), "4 min 5 s");
    }

    #[test]
    fn a_table_gets_one_amount_in_the_biggest_unit() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10 * DAY);
        let ago = |secs| short(now - Duration::from_secs(secs), now);
        assert_eq!(ago(0), "now");
        assert_eq!(ago(59), "now");
        assert_eq!(ago(60), "1\u{a0}min");
        assert_eq!(ago(HOUR - 1), "59\u{a0}min");
        assert_eq!(ago(4 * HOUR + 1800), "4\u{a0}h");
        assert_eq!(ago(DAY), "1\u{a0}d");
        assert_eq!(ago(99 * DAY + 5), "99\u{a0}d");
        assert_eq!(ago(100 * DAY), "99+\u{a0}d", "the column holds two figures");
        assert_eq!(
            short(now + Duration::from_secs(5), now),
            "now",
            "a clock set back"
        );
    }
}
