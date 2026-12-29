use std::time::{Duration, SystemTime};

use envai::core::utc::{parse, written};

fn at(millis: u64) -> Option<SystemTime> {
    Some(SystemTime::UNIX_EPOCH + Duration::from_millis(millis))
}

#[test]
fn a_moment_in_universal_time_is_read_to_the_millisecond() {
    assert_eq!(parse("2026-12-06T15:15:48.227Z"), at(1_796_570_148_227));
    assert_eq!(parse("1970-01-01T00:00:00Z"), at(0));
    assert_eq!(parse("2000-03-01T00:00:00Z"), at(951_868_800_000));
}

#[test]
fn a_fraction_is_read_to_the_millisecond_whatever_its_length() {
    let second = 1_796_570_148_000;
    assert_eq!(parse("2026-12-06T15:15:48.5Z"), at(second + 500));
    assert_eq!(parse("2026-12-06T15:15:48.05Z"), at(second + 50));
    assert_eq!(parse("2026-12-06T15:15:48.227999Z"), at(second + 227));
    assert_eq!(parse("2026-12-06T15:15:48.Z"), None);
    assert_eq!(parse("2026-12-06T15:15:48.2a7Z"), None);
}

#[test]
fn a_leap_day_is_a_day_only_in_a_leap_year() {
    assert_eq!(parse("2024-02-29T23:59:59Z"), at(1_709_251_199_000));
    assert_eq!(parse("2023-02-29T00:00:00Z"), None);
    assert!(parse("2000-02-29T00:00:00Z").is_some());
    assert_eq!(
        parse("2100-02-29T00:00:00Z"),
        None,
        "a century is not a leap year"
    );
    assert!(
        parse("2400-02-29T00:00:00Z").is_some(),
        "unless it is a fourth one"
    );
    assert!(parse("2026-04-30T00:00:00Z").is_some());
    assert_eq!(parse("2026-04-31T00:00:00Z"), None);
}

#[test]
fn what_is_not_a_moment_in_universal_time_is_nothing() {
    for wrong in [
        "",
        "2026-12-06T15:15:48.227",
        "2026-12-06T15:15:48+01:00",
        "2026-12-06 15:15:48Z",
        "2026-13-06T15:15:48Z",
        "2026-00-06T15:15:48Z",
        "2026-12-00T15:15:48Z",
        "2026-12-06T24:00:00Z",
        "2026-12-06T23:60:00Z",
        "2026-12-06T23:59:60Z",
        "2026-12-06T23:59Z",
        "2026-12-06T23:59:59:59Z",
        "2026-12T23:59:59Z",
        "2026-12-06-01T23:59:59Z",
        "1969-12-31T23:59:59Z",
        "10000-01-01T00:00:00Z",
        "99999999999999999999-01-01T00:00:00Z",
        "2026-1a-06T15:15:48Z",
        "+2026-12-06T15:15:48Z",
        "2026--12-06T15:15:48Z",
    ] {
        assert_eq!(parse(wrong), None, "{wrong}");
    }
    assert!(parse("9999-12-31T23:59:59Z").is_some());
}

#[test]
fn a_start_as_ps_tells_it_is_read() {
    use envai::core::utc::parse_ps;
    assert_eq!(parse_ps("Tue Dec  1 13:15:00 2026"), at(1_796_130_900_000));
    assert_eq!(parse_ps("Thu Jan 1 00:00:00 1970"), at(0));
    for not in [
        "",
        "Tue Dez 1 13:15:00 2026",
        "Tue Dec 32 13:15:00 2026",
        "Tue Dec 1 13:15 2026",
        "Tue Dec 1 13:15:00",
        "Tue Dec 1 13:15:00 2026 x",
        "Tue Dec -1 13:15:00 2026",
    ] {
        assert_eq!(parse_ps(not), None, "{not}");
    }
}

/// Written back to the second, as a moment without a zone is written; the
/// last day of a leap year and the first of the next both land right.
#[test]
fn a_moment_is_written_as_it_is_read() {
    let back = |text: &str| written(parse(&format!("{text}Z")).unwrap());
    for text in [
        "1970-01-01T00:00:00",
        "2024-02-29T23:59:59",
        "2024-12-31T12:30:05",
        "2025-01-01T00:00:00",
        "2026-12-06T15:15:48",
    ] {
        assert_eq!(back(text), text);
    }
    let before = SystemTime::UNIX_EPOCH - Duration::from_secs(1);
    assert_eq!(written(before), "1970-01-01T00:00:00");
}
