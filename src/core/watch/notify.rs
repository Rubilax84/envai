//! One notice to the person for a run that found something. The text goes
//! to the system's own command as an argument, never into a script, and is
//! made safe to show and short first.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::core::bounded;
use crate::core::programs;
use crate::core::scan::shown;

const LIMIT: Duration = Duration::from_secs(10);
const TITLE: &str = "envai";
/// A program that shows a notice as its own on macOS: one shown through
/// `osascript` is Script Editor's, and a click on it opens Script Editor.
const NOTIFIER: &str = "terminal-notifier";
/// What a click on a notice runs: a terminal with `envai watch` in it. A
/// fixed text, nothing of the notice's in it.
const ON_CLICK: &str = "osascript -e 'tell application \"Terminal\"' -e 'activate' -e 'do script \"envai watch\"' -e 'end tell'";
/// Each notice takes the place of the one before.
const GROUP: &str = "dev.envai.watch";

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

/// The arguments `terminal-notifier` shows `text` by.
pub fn notifier_args(text: &str) -> Vec<OsString> {
    let text = shown(text);
    let args = [
        "-title", TITLE, "-group", GROUP, "-execute", ON_CLICK, "-message", &text,
    ];
    args.into_iter().map(OsString::from).collect()
}

/// `terminal-notifier` on `path`, on macOS alone.
pub fn notifier(macos: bool, path: Option<OsString>) -> Option<PathBuf> {
    macos.then(|| programs::find(NOTIFIER, path, &[])).flatten()
}

/// Shown, where the system has the command; whether it was. On macOS
/// through `terminal-notifier` where it is installed, and else, or where it
/// fails, through `osascript`.
pub fn tell(text: &str) -> bool {
    let macos = cfg!(target_os = "macos");
    let own = notifier(macos, std::env::var_os("PATH"));
    told(macos, own, text, ran)
}

/// Shown by `run`: through `own` first where there is one.
fn told(
    macos: bool,
    own: Option<PathBuf>,
    text: &str,
    mut run: impl FnMut(&Path, Vec<OsString>) -> bool,
) -> bool {
    if own.is_some_and(|program| run(&program, notifier_args(text))) {
        return true;
    }
    let (program, args) = argv(macos, text);
    run(Path::new(program), args)
}

fn ran(program: &Path, args: Vec<OsString>) -> bool {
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
        let args = notifier_args(&text);
        let args: Vec<_> = args.iter().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(
            args[..7],
            [
                "-title", "envai", "-group", GROUP, "-execute", ON_CLICK, "-message"
            ]
        );
        assert_eq!(args[7], said, "made safe and short the same way");
        assert!(
            !ON_CLICK.contains("quarantined"),
            "nothing of the notice runs on a click"
        );
        let (program, args) = argv(false, "found");
        assert_eq!(program, "notify-send");
        assert_eq!(
            args,
            ["-a", "envai", "--", "envai", "found"].map(OsString::from)
        );
    }

    #[test]
    fn terminal_notifier_is_used_on_macos_where_it_is_installed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().as_os_str().to_owned());
        assert_eq!(notifier(true, path.clone()), None, "not installed");
        let program = dir.path().join(NOTIFIER);
        std::fs::write(&program, "").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(notifier(true, path.clone()), Some(program));
        assert_eq!(notifier(false, path), None, "macOS alone");
    }

    #[test]
    fn the_system_command_shows_it_where_terminal_notifier_is_missing_or_fails() {
        let own = Some(PathBuf::from("/bin/terminal-notifier"));
        for (installed, works, asked) in [
            (true, true, vec!["/bin/terminal-notifier"]),
            (true, false, vec!["/bin/terminal-notifier", "osascript"]),
            (false, true, vec!["osascript"]),
        ] {
            let mut ran = Vec::new();
            let shown = told(
                true,
                own.clone().filter(|_| installed),
                "x",
                |program, _| {
                    ran.push(program.to_str().unwrap().to_owned());
                    works || program.ends_with("osascript")
                },
            );
            assert!(shown);
            assert_eq!(ran, asked);
        }
        let shown = told(true, None, "x", |_, _| false);
        assert!(!shown, "said where nothing could show it");
    }
}
