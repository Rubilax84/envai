//! What was moved, shown in the file manager: selected in the Finder, or
//! its folder opened on Linux. Nothing is changed.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Result, bail};

use crate::core::bounded;
use crate::core::programs;

const LIMIT: Duration = Duration::from_secs(10);

/// The command that shows `item`, and its arguments.
pub fn argv(macos: bool, item: &Path) -> (&'static str, Vec<OsString>) {
    match macos {
        true => ("open", vec!["-R".into(), item.into()]),
        false => {
            let folder = item.parent().unwrap_or(item);
            ("xdg-open", vec![folder.into()])
        }
    }
}

pub fn show(item: &Path) -> Result<()> {
    let (program, args) = argv(cfg!(target_os = "macos"), item);
    run(program, &programs::here(program), args)
}

/// `file`, the program known as `name`.
fn run(name: &str, file: &Path, args: Vec<OsString>) -> Result<()> {
    let mut command = Command::new(file);
    command.args(args);
    match bounded::output(&mut command, LIMIT, 4096) {
        Ok(done) if done.status.success() => Ok(()),
        _ => bail!("{name} could not show it"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_finder_selects_it_and_linux_opens_its_folder() {
        let item = Path::new("/c/scan/quarantine/20261217-x/item");
        let (program, args) = argv(true, item);
        assert_eq!((program, args), ("open", vec!["-R".into(), item.into()]));
        let (program, args) = argv(false, item);
        assert_eq!(
            (program, args),
            (
                "xdg-open",
                vec![OsString::from("/c/scan/quarantine/20261217-x")]
            )
        );
    }

    #[test]
    fn a_file_manager_that_fails_is_said() {
        let run = |file: &str| run("open", Path::new(file), Vec::new());
        assert!(run("/usr/bin/true").is_ok());
        let error = run("/usr/bin/false").unwrap_err();
        assert_eq!(error.to_string(), "open could not show it");
        assert!(run("/no/such/open").is_err());
    }
}
