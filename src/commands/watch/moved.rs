//! What a run moved, told of once more where it is missed: at the next start
//! of each profile that read it. A run's notice can be shown while nobody
//! looks, and an agent whose plugin is gone does not say so.

use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::Path;

use anyhow::Result;

use crate::commands::app::App;
use crate::core::watch::readers::Readers;
use crate::core::watch::sweep::Done;
use crate::core::watch::untold::{self, Gone};
use crate::ui::watch as said;

/// Each profile of `readers` that lost something is told of it at its next
/// start.
pub(super) fn keep(config_dir: &Path, done: &Done, readers: &Readers) -> Result<()> {
    let gone = done.moved.iter().map(|(id, manifest)| Gone {
        id,
        unit: &manifest.original,
        profiles: readers.profiles(&manifest.original),
    });
    untold::add(config_dir, &gone.collect::<Vec<_>>())
}

/// Before an agent starts in `profile` with `args`: one line, once, to a
/// person at the terminal. Where what the agent prints is for a program it
/// is not said, and waits for a start where it can be.
pub fn tell(app: &App, profile: &Path, args: &[OsString]) {
    let at_terminal = std::io::stdout().is_terminal() && std::io::stderr().is_terminal();
    if !at_terminal || is_clean(args) {
        return;
    }
    let moved = untold::take(&app.paths.config_dir, profile);
    if let Some(line) = said::at_start(&moved, app.home()) {
        eprintln!("{line}");
    }
}

/// Whether the agent is asked for its version, its help or JSON, of which
/// envai's words are no part.
fn is_clean(args: &[OsString]) -> bool {
    let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
    let is_json = |arg: &str| arg.starts_with("--output-format=") && arg.contains("json");
    let asks = |arg: &str| {
        matches!(arg, "--version" | "-v" | "-V" | "--help" | "-h") || arg.starts_with("--json")
    };
    let mut options = args.iter().take_while(|arg| *arg != "--");
    let first = args.first().map(|arg| arg.as_ref());
    // Its value, a word of its own or not, is told by its name.
    let mut formats = args.windows(2).filter(|pair| pair[0] == "--output-format");
    matches!(first, Some("help" | "version"))
        || formats.any(|pair| pair[1].contains("json"))
        || options.any(|arg| asks(arg) || is_json(arg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_for_a_version_help_or_json_stays_as_the_agent_prints_it() {
        let clean = |line: &str| {
            let args: Vec<OsString> = line.split_whitespace().map(OsString::from).collect();
            is_clean(&args)
        };
        for line in [
            "--version",
            "-v",
            "-V",
            "--help",
            "mcp -h",
            "help",
            "version",
            "exec --json hi",
            "-p hi --json-schema {}",
            "-p hi --output-format json",
            "-p hi --output-format stream-json",
            "--output-format=json",
            "-p --output-format=stream-json hi",
        ] {
            assert!(clean(line), "{line}");
        }
        for line in [
            "",
            "--model opus",
            "fix the version",
            "-p help",
            "-p hi --output-format text",
            "--output-format",
            "-- --version",
        ] {
            assert!(!clean(line), "{line}");
        }
    }
}
