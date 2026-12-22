//! `ps` and `lsof`, asked about this user's processes. Each is given a time
//! to answer: `lsof` can wait on a disk of the network that does not.

use std::process::Command;
use std::time::Duration;

use super::bounded;

const LIMIT: Duration = Duration::from_secs(5);
/// Far more than either prints for the processes of one person.
const MOST: usize = 16 * 1024 * 1024;

/// What `program` prints, in the words and the time zone envai reads;
/// nothing where it cannot be started or does not answer in time.
pub(super) fn said(program: &str, args: &[&str]) -> String {
    said_within(program, args, LIMIT)
}

fn said_within(program: &str, args: &[&str], limit: Duration) -> String {
    let mut asking = Command::new(program);
    asking.args(args).env("LC_ALL", "C").env("TZ", "UTC");
    bounded::output(&mut asking, limit, MOST).map_or_else(
        |_| String::new(),
        |said| String::from_utf8_lossy(&said.stdout).into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn it_is_asked_in_the_words_and_the_zone_envai_reads() {
        let words = said("/bin/sh", &["-c", "echo $LC_ALL $TZ; echo no >&2; exit 1"]);
        assert_eq!(words, "C UTC\n", "a failure's answer counts too");
    }

    #[test]
    fn one_that_sleeps_or_is_not_there_says_nothing_and_holds_nobody() {
        let began = Instant::now();
        let limit = Duration::from_millis(100);
        assert_eq!(
            said_within("/bin/sh", &["-c", "echo part; exec sleep 20"], limit),
            ""
        );
        assert!(began.elapsed() < Duration::from_secs(10));
        assert_eq!(said("/nonexistent/lsof", &[]), "");
    }
}
