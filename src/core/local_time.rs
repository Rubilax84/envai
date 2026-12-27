//! A moment as a person reads it: their own clock, with its offset from
//! the universal time, `2026-12-17 12:53:18 +02:00`. Only `date` knows the
//! zone without a database of zones (and envai uses no unsafe code to ask
//! the C library); where it cannot say, the universal time stands in, said
//! as such.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use super::{bounded, utc};

/// What tells the local time.
const DATE: &str = "/bin/date";
const LIMIT: Duration = Duration::from_secs(5);
/// What `date` is asked to print.
const FORMAT: &str = "+%Y-%m-%d %H:%M:%S %z";

/// `at` on the person's clock.
pub fn shown(at: SystemTime) -> String {
    shown_by(Path::new(DATE), at, None)
}

/// `at` as `date` at `program` tells it, in zone `zone` where one is given.
fn shown_by(program: &Path, at: SystemTime, zone: Option<&str>) -> String {
    let secs = at
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let mut command = Command::new(program);
    match cfg!(target_os = "macos") {
        true => command.args(["-r", &secs.to_string()]),
        false => command.args(["-d", &format!("@{secs}")]),
    };
    command.arg(FORMAT).stdin(Stdio::null());
    if let Some(zone) = zone {
        command.env("TZ", zone);
    }
    let said = bounded::output(&mut command, LIMIT, 256).ok();
    let said = said.filter(|said| said.status.success());
    let said = said.and_then(|said| String::from_utf8(said.stdout).ok());
    said.and_then(|said| with_colon(said.trim()))
        .unwrap_or_else(|| universal(at))
}

/// `2026-12-17 12:53:18 +0200` written with the offset's colon; none where
/// it is not that shape.
fn with_colon(text: &str) -> Option<String> {
    if !fits(text, "dddd-dd-dd dd:dd:dd sdddd") {
        return None;
    }
    let (time, zone) = text.split_at(text.len() - 2);
    Some(format!("{time}:{zone}"))
}

fn universal(at: SystemTime) -> String {
    format!("{} +00:00", utc::written(at).replacen('T', " ", 1))
}

/// The moment `text` begins with, as `shown` writes one, and what follows it
/// after a space.
pub fn led_by(text: &str) -> Option<(SystemTime, &str)> {
    let (at, rest) = text.split_at_checked(SHAPE.len())?;
    if !fits(at, SHAPE) {
        return None;
    }
    let (moment, offset) = at.split_at("dddd-dd-dd dd:dd:dd".len());
    let on_its_clock = utc::parse(&format!("{}Z", moment.replacen(' ', "T", 1)))?;
    let number = |from: usize| offset[from..from + 2].parse::<u64>().ok();
    let ahead = Duration::from_secs((number(2)? * 60 + number(5)?) * 60);
    let at = match offset.as_bytes()[1] {
        b'-' => on_its_clock.checked_add(ahead)?,
        _ => on_its_clock.checked_sub(ahead)?,
    };
    Some((at, rest.strip_prefix(' ')?))
}

/// Of a moment with its offset.
const SHAPE: &str = "dddd-dd-dd dd:dd:dd sdd:dd";

/// Whether `text` has the shape `shape`: `d` a digit, `s` a sign, any other
/// character itself.
pub fn fits(text: &str, shape: &str) -> bool {
    text.len() == shape.len()
        && text
            .chars()
            .zip(shape.chars())
            .all(|(c, shape)| match shape {
                'd' => c.is_ascii_digit(),
                's' => c == '+' || c == '-',
                _ => c == shape,
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Duration = Duration::from_secs(1_797_504_798);

    #[test]
    fn a_moment_is_told_on_the_clock_of_the_zone_with_its_offset() {
        let at = SystemTime::UNIX_EPOCH + AT;
        let date = Path::new(DATE);
        assert_eq!(
            shown_by(date, at, Some("UTC")),
            "2026-12-17 10:53:18 +00:00"
        );
        assert_eq!(
            shown_by(date, at, Some("Asia/Kolkata")),
            "2026-12-17 16:23:18 +05:30"
        );
        assert_eq!(
            shown_by(date, at, Some("America/New_York")),
            "2026-12-17 05:53:18 -05:00"
        );
        let summer = at - Duration::from_secs(180 * 86_400);
        assert!(shown_by(date, summer, Some("Europe/Kyiv")).ends_with(" +03:00"));
        assert_eq!(shown(at).len(), "2026-12-17 10:53:18 +00:00".len());
    }

    #[test]
    fn a_moment_written_on_any_clock_is_read_back_with_what_follows_it() {
        let at = SystemTime::UNIX_EPOCH + AT;
        for zone in ["UTC", "Asia/Kolkata", "America/New_York"] {
            let line = format!("{} moved 1", shown_by(Path::new(DATE), at, Some(zone)));
            assert_eq!(led_by(&line), Some((at, "moved 1")), "{zone}");
        }
        for not_one in [
            "",
            "moved 1",
            "2026-12-17 10:53:18 +00:00",
            "2026-12-17 10:53:18 +00:00.",
            "2026-13-17 10:53:18 +00:00 moved 1",
            "2026-12-17T10:53:18 +00:00 moved 1",
            "2026-12-17 10:53:18 +00:0é moved 1",
        ] {
            assert_eq!(led_by(not_one), None, "{not_one}");
        }
    }

    #[test]
    fn where_date_cannot_say_the_universal_time_stands_in() {
        let at = SystemTime::UNIX_EPOCH + AT;
        let none = Path::new("/no/such/date");
        assert_eq!(shown_by(none, at, None), "2026-12-17 10:53:18 +00:00");
        let echo = Path::new("/bin/echo");
        assert_eq!(
            shown_by(echo, at, None),
            "2026-12-17 10:53:18 +00:00",
            "not its shape"
        );
        let dir = tempfile::tempdir().unwrap();
        let failing = dir.path().join("date");
        std::fs::write(
            &failing,
            "#!/bin/sh\necho '2026-12-17 12:53:18 +0200'\nexit 1\n",
        )
        .unwrap();
        let mut mode = std::fs::metadata(&failing).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut mode, 0o755);
        std::fs::set_permissions(&failing, mode).unwrap();
        assert_eq!(
            shown_by(&failing, at, None),
            "2026-12-17 10:53:18 +00:00",
            "a date that failed"
        );
        assert_eq!(
            with_colon("2026-12-17 12:53:18 -0930").unwrap(),
            "2026-12-17 12:53:18 -09:30"
        );
        for broken in [
            "",
            "2026-12-17 12:53:18 0200",
            "2026-12-17 12:53:18 +02:00",
            "x026-12-17 12:53:18 +0200",
        ] {
            assert_eq!(with_colon(broken), None, "{broken}");
        }
    }
}
