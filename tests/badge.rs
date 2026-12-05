//! The profile's name on an iTerm2 pane while its agent runs: written only
//! where the terminal draws it, and taken off once the agent is done.

use std::ffi::OsStr;
use std::io::{self, Write};

use envai::core::badge::Badge;

const SET_WORK: &str = "\x1b]1337;SetBadgeFormat=d29yaw==\x07";
const CLEAR: &str = "\x1b]1337;SetBadgeFormat=\x07";

fn iterm() -> Option<&'static OsStr> {
    Some(OsStr::new("iTerm2"))
}

fn written(name: &str, terminal: Option<&OsStr>, tmux: Option<&OsStr>) -> (String, String) {
    let mut out = Vec::new();
    let badge = Badge::show(&mut out, name, terminal, tmux);
    drop(badge);
    let all = String::from_utf8(out).unwrap();
    let mut shown = Vec::new();
    let kept = Badge::show(&mut shown, name, terminal, tmux);
    std::mem::forget(kept);
    (String::from_utf8(shown).unwrap(), all)
}

#[test]
fn iterm_shows_the_name_while_the_badge_lives_and_takes_it_off_after() {
    let (while_alive, after) = written("work", iterm(), None);
    assert_eq!(while_alive, SET_WORK);
    assert_eq!(after, format!("{SET_WORK}{CLEAR}"));
}

#[test]
fn another_terminal_tmux_or_a_profile_without_a_name_get_nothing() {
    for (name, terminal, tmux) in [
        ("work", None, None),
        ("work", Some(OsStr::new("WezTerm")), None),
        (
            "work",
            iterm(),
            Some(OsStr::new("/tmp/tmux-501/default,1,0")),
        ),
        ("", iterm(), None),
    ] {
        assert_eq!(
            written(name, terminal, tmux),
            (String::new(), String::new()),
            "{name:?} {terminal:?} {tmux:?}"
        );
    }
}

/// iTerm2 fills in `\(…)` in a badge; the name is shown as it is written.
#[test]
fn a_backslash_in_the_name_is_doubled_before_it_is_encoded() {
    let (shown, _) = written(r"a\(b)", iterm(), None);
    // base64 of `a\\(b)`
    assert_eq!(shown, "\x1b]1337;SetBadgeFormat=YVxcKGIp\x07");
}

/// A terminal that would not take the badge is not written to again.
#[test]
fn a_badge_that_could_not_be_written_is_not_taken_off() {
    struct Refuses(usize);
    impl Write for Refuses {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            self.0 += 1;
            Err(io::Error::other("gone"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut out = Refuses(0);
    drop(Badge::show(&mut out, "work", iterm(), None));
    assert_eq!(out.0, 1, "one try to show it, none to take it off");
}
