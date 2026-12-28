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

/// The arguments `terminal-notifier` shows `text` by, with `click` run on
/// a click where there is one.
pub fn notifier_args(text: &str, click: Option<&str>) -> Vec<OsString> {
    let text = shown(text);
    let mut args = vec!["-title", TITLE, "-group", GROUP];
    if let Some(click) = click {
        args.extend(["-execute", click]);
    }
    args.extend(["-message", &text]);
    args.into_iter().map(OsString::from).collect()
}

/// `terminal-notifier` on `path`, on macOS alone.
pub fn notifier(macos: bool, path: Option<OsString>) -> Option<PathBuf> {
    macos.then(|| programs::find(NOTIFIER, path, &[])).flatten()
}

/// How a notice went.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// Whether anything showed it.
    pub shown: bool,
    /// What `terminal-notifier` said where it was there and failed: then the
    /// notice, if shown, is the system's (on macOS Script Editor's).
    pub refused: Option<String>,
}

impl Shown {
    /// By another program, so the system's were not needed.
    pub fn elsewhere() -> Self {
        Self {
            shown: true,
            refused: None,
        }
    }
}

/// Shown where the system has the command. On macOS through
/// `terminal-notifier` where it is installed, and else, or where it fails,
/// through `osascript`.
pub fn tell(text: &str, click: Option<&str>) -> Shown {
    let macos = cfg!(target_os = "macos");
    let own = notifier(macos, std::env::var_os("PATH"));
    told(macos, own, text, click, ran)
}

/// Shown by `run`: through `own` first where there is one.
fn told(
    macos: bool,
    own: Option<PathBuf>,
    text: &str,
    click: Option<&str>,
    mut run: impl FnMut(&Path, Vec<OsString>) -> Result<(), String>,
) -> Shown {
    let refused = match own.map(|program| run(&program, notifier_args(text, click))) {
        Some(Ok(())) => {
            return Shown {
                shown: true,
                refused: None,
            };
        }
        Some(Err(why)) => Some(why),
        None => None,
    };
    let (program, args) = argv(macos, text);
    let shown = run(&programs::here(program), args).is_ok();
    Shown { shown, refused }
}

/// Run; where it fails, why: its last line of output, else how it ended.
fn ran(program: &Path, args: Vec<OsString>) -> Result<(), String> {
    let mut command = Command::new(program);
    command.args(args);
    let done = bounded::output(&mut command, LIMIT, 4096).map_err(|error| error.to_string())?;
    if done.status.success() {
        return Ok(());
    }
    let said = [&done.stderr, &done.stdout].map(|out| String::from_utf8_lossy(out).into_owned());
    let last = said
        .iter()
        .flat_map(|out| out.lines().rev())
        .map(str::trim)
        .find(|line| !line.is_empty());
    Err(match last {
        Some(line) => shown(line),
        None => done.status.to_string(),
    })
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
        let click = "/usr/bin/open '/c/scan/watch.command'";
        let args = notifier_args(&text, Some(click));
        let args: Vec<_> = args.iter().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(
            args,
            [
                "-title", "envai", "-group", GROUP, "-execute", click, "-message", said
            ],
            "made safe and short the same way"
        );
        let args = notifier_args(&text, None);
        let args: Vec<_> = args.iter().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(
            args,
            ["-title", "envai", "-group", GROUP, "-message", said],
            "no click where none could be made"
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
        let refused = || Some("not allowed".to_owned());
        for (installed, works, system, asked, want) in [
            (
                true,
                true,
                true,
                vec!["terminal-notifier"],
                Shown {
                    shown: true,
                    refused: None,
                },
            ),
            (
                true,
                false,
                true,
                vec!["terminal-notifier", "osascript"],
                Shown {
                    shown: true,
                    refused: refused(),
                },
            ),
            (
                true,
                false,
                false,
                vec!["terminal-notifier", "osascript"],
                Shown {
                    shown: false,
                    refused: refused(),
                },
            ),
            (
                false,
                true,
                true,
                vec!["osascript"],
                Shown {
                    shown: true,
                    refused: None,
                },
            ),
            (
                false,
                true,
                false,
                vec!["osascript"],
                Shown {
                    shown: false,
                    refused: None,
                },
            ),
        ] {
            let mut ran = Vec::new();
            let got = told(
                true,
                own.clone().filter(|_| installed),
                "x",
                Some("click"),
                |program, args| {
                    let click = args.iter().any(|arg| arg == "click");
                    assert_eq!(
                        click,
                        !program.ends_with("osascript"),
                        "the click goes to terminal-notifier alone"
                    );
                    let name = program.file_name().unwrap();
                    ran.push(name.to_str().unwrap().to_owned());
                    match program.ends_with("osascript") {
                        true if system => Ok(()),
                        false if works => Ok(()),
                        _ => Err("not allowed".to_owned()),
                    }
                },
            );
            assert_eq!(
                got, want,
                "installed {installed}, works {works}, system {system}"
            );
            assert_eq!(ran, asked);
        }
    }

    fn script(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let file = dir.join("notifier");
        std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    #[test]
    fn a_failure_says_why_by_its_last_line_or_how_it_ended() {
        let dir = tempfile::tempdir().unwrap();
        let run = |body: &str| ran(&script(dir.path(), body), Vec::new());
        assert_eq!(run("exit 0"), Ok(()));
        assert_eq!(
            run("echo 'Could not request: not allowed'; echo; exit 3"),
            Err("Could not request: not allowed".into()),
            "the last line of stdout, as terminal-notifier says it"
        );
        assert_eq!(
            run("echo out; echo 'on stderr' >&2; exit 1"),
            Err("on stderr".into()),
            "stderr before stdout"
        );
        assert_eq!(
            run("printf '\\033[31mred\\n'; exit 2"),
            Err("\\u{001B}[31mred".into()),
            "made safe"
        );
        let silent = run("exit 3").unwrap_err();
        assert!(silent.contains('3'), "how it ended: {silent}");
        let missing = ran(&dir.path().join("none"), Vec::new()).unwrap_err();
        assert!(!missing.is_empty(), "it could not start");
    }
}
