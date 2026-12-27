//! A moment as a program writes it in JSON, `2026-12-06T15:15:48.227Z`.

use std::time::{Duration, SystemTime};

const DAY: u64 = 24 * 60 * 60;
/// The last second of the year 9999.
const LAST_DATE: u64 = 253_402_300_799;

/// `time` in whole seconds of the Unix time, as resets are named; a time
/// before 1970 is 0.
pub fn unix_seconds(time: SystemTime) -> i64 {
    let since = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
}
/// Four digits: a longer year is not a date, and counting up to it would hang.
const LAST_YEAR: u64 = 9999;

/// Only the universal time is read: a moment given in another zone, or
/// written any other way, is not a moment that can be told.
pub fn parse(text: &str) -> Option<SystemTime> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let [year, month, day] = fields(date, '-')?;
    let (time, fraction) = match time.split_once('.') {
        Some((time, fraction)) => (time, Some(fraction)),
        None => (time, None),
    };
    let [hour, minute, second] = fields(time, ':')?;
    let real = (1..=12).contains(&month)
        && (1..=days_in(year, month)).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    let millis = millis(fraction)?;
    if !real || !(1970..=LAST_YEAR).contains(&year) {
        return None;
    }
    let days = days_since_1970(year, month, day);
    let secs = days * DAY + hour * 3600 + minute * 60 + second;
    let since = Duration::from_secs(secs) + Duration::from_millis(millis);
    Some(SystemTime::UNIX_EPOCH + since)
}

/// The moment `seconds` after 1970. None after the year 9999, as only a
/// damaged file gives: to write it as a date would take for ever.
pub fn moment(seconds: u64) -> Option<SystemTime> {
    (seconds <= LAST_DATE).then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}

/// The other way round, to the second and without a zone, as a moment is
/// written where no zone is said: `2026-12-06T15:15:48`. A time before 1970
/// is 1970.
pub fn written(time: SystemTime) -> String {
    let secs = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (mut days, second) = (secs / DAY, secs % DAY);
    let mut year = 1970;
    while days >= days_of(year) {
        days -= days_of(year);
        year += 1;
    }
    let mut month = 1;
    while days >= days_in(year, month) {
        days -= days_in(year, month);
        month += 1;
    }
    let (hour, minute, second) = (second / 3600, second % 3600 / 60, second % 60);
    format!(
        "{year:04}-{month:02}-{:02}T{hour:02}:{minute:02}:{second:02}",
        days + 1
    )
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The number of the month called `name` in three letters, `Dec`.
pub fn month_named(name: &str) -> Option<usize> {
    Some(MONTHS.iter().position(|month| *month == name)? + 1)
}

/// When `ps -o lstart=` says a process started, run with `TZ=UTC` and
/// `LC_ALL=C`: `Tue Dec  1 13:15:00 2026`.
pub fn parse_ps(text: &str) -> Option<SystemTime> {
    let mut words = text.split_whitespace();
    let (_weekday, month, day, time, year) = (
        words.next()?,
        words.next()?,
        words.next()?,
        words.next()?,
        words.next()?,
    );
    if words.next().is_some() {
        return None;
    }
    let month = month_named(month)?;
    let day = number(day)?;
    parse(&format!("{year}-{month:02}-{day:02}T{time}Z"))
}

fn fields(text: &str, between: char) -> Option<[u64; 3]> {
    let mut parts = text.split(between).map(number);
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

fn number(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// The first three digits of a fraction of a second. A point is followed by
/// at least one.
fn millis(fraction: Option<&str>) -> Option<u64> {
    let Some(fraction) = fraction else {
        return Some(0);
    };
    number(fraction)?;
    let kept: String = fraction.chars().chain("00".chars()).take(3).collect();
    kept.parse().ok()
}

fn is_leap(year: u64) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn days_in(year: u64, month: u64) -> u64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn days_of(year: u64) -> u64 {
    if is_leap(year) { 366 } else { 365 }
}

fn days_since_1970(year: u64, month: u64, day: u64) -> u64 {
    let years: u64 = (1970..year).map(days_of).sum();
    let months: u64 = (1..month).map(|m| days_in(year, m)).sum();
    years + months + day - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_told_up_to_the_last_year_of_four_digits() {
        let written = |seconds| moment(seconds).map(written);
        assert_eq!(written(0).as_deref(), Some("1970-01-01T00:00:00"));
        let last = Some("9999-12-31T23:59:59");
        assert_eq!(written(LAST_DATE).as_deref(), last);
        assert_eq!(written(LAST_DATE + 1), None);
        assert_eq!(written(u64::MAX), None);
    }
}
