//! How long something takes or took, in the words of a person.

use std::time::{Duration, SystemTime};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// From then till now. A clock that was set back makes it nothing.
pub fn since(then: SystemTime, now: SystemTime) -> String {
    let passed = now.duration_since(then).unwrap_or_default();
    match passed.as_secs() {
        secs if secs < MINUTE => "under a minute".into(),
        secs if secs < HOUR => format!("{} min", secs / MINUTE),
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
        0 => format!("{big} {of_big}"),
        small => format!("{big} {of_big} {small} {of_small}"),
    }
}
