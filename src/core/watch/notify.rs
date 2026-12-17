//! One notice to the person for a run that found something. The text goes
//! to the system's own command as an argument, never into a script, and is
//! made safe to show and short first.

use std::ffi::OsString;
use std::process::Command;
use std::time::Duration;

use crate::core::bounded;
use crate::core::scan::shown;

const LIMIT: Duration = Duration::from_secs(10);
const TITLE: &str = "envai";

/// The command that shows `text` on this system, and its arguments.
pub fn argv(macos: bool, text: &str) -> (&'static str, Vec<OsString>) {
    let text = shown(text);
    let args: Vec<&str> = match macos {
        true => vec![
            "-e",
            "on run argv",
            "-e",
            "display notification (item 1 of argv) with title \"envai\"",
            "-e",
            "end run",
            "--",
            &text,
        ],
        false => vec!["-a", TITLE, "--", TITLE, &text],
    };
    let program = if macos { "osascript" } else { "notify-send" };
    (program, args.into_iter().map(OsString::from).collect())
}

/// Shown, where the system has the command; whether it was.
pub fn tell(text: &str) -> bool {
    let (program, args) = argv(cfg!(target_os = "macos"), text);
    let mut command = Command::new(program);
    command.args(args);
    bounded::output(&mut command, LIMIT, 4096).is_ok_and(|done| done.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_is_an_argument_made_safe_and_short() {
        let text = format!("quarantined \"x\" end run\u{1b}[31m {}", "y".repeat(300));
        let (program, args) = argv(true, &text);
        assert_eq!(program, "osascript");
        let script: Vec<_> = args[..7].iter().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(
            script.concat(),
            "-eon run argv-edisplay notification (item 1 of argv) with title \"envai\"-eend run--"
        );
        let said = args[7].to_str().unwrap();
        assert!(
            said.starts_with("quarantined \"x\" end run\\u{001B}[31m"),
            "{said}"
        );
        assert!(said.ends_with('…') && said.chars().count() <= 131, "{said}");
        let (program, args) = argv(false, "found");
        assert_eq!(program, "notify-send");
        assert_eq!(
            args,
            ["-a", "envai", "--", "envai", "found"].map(OsString::from)
        );
    }
}
