//! What a click on a notice of the watch does on macOS: it opens a
//! `.command` file, and Terminal runs `envai watch` in it. Opening a file
//! asks macOS for nothing. Telling Terminal what to run through AppleScript
//! would have `terminal-notifier` ask to control Terminal, a grant any
//! program that runs it could then use.

use std::path::Path;

use anyhow::{Context, Result};

use crate::core::fsutil::{private_dir, write_own_program};
use crate::core::text::single_quoted;

const DIR: &str = "scan";
const FILE: &str = "watch.command";

/// The file's text: `envai` at `envai` shows the watch, and a shell stays
/// open after it, as a terminal opened by hand would.
pub fn script(envai: &str) -> String {
    format!(
        "#!/bin/sh\n# Written by envai: a click on a notice of the watch opens this file.\n{} watch\nexec \"${{SHELL:-/bin/sh}}\" -l\n",
        single_quoted(envai)
    )
}

/// The file written anew under `config_dir`, and the command a click runs to
/// open it. Nothing of a notice is in either.
pub fn prepared(config_dir: &Path, envai: &Path) -> Result<String> {
    let envai = envai.to_str().context("the path of envai is not UTF-8")?;
    let dir = config_dir.join(DIR);
    private_dir(&dir)?;
    let file = dir.join(FILE);
    write_own_program(&file, script(envai).as_bytes())?;
    let file = file
        .to_str()
        .context("the folder of envai's settings is not UTF-8")?;
    Ok(format!("/usr/bin/open {}", single_quoted(file)))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    use super::*;

    #[test]
    fn the_file_runs_the_watch_with_its_path_quoted_and_keeps_a_shell() {
        let text = script("/a b/it's/envai");
        assert!(text.starts_with("#!/bin/sh\n"), "{text}");
        assert!(text.contains("\n'/a b/it'\\''s/envai' watch\n"), "{text}");
        assert!(text.ends_with("exec \"${SHELL:-/bin/sh}\" -l\n"), "{text}");
        let checked = Command::new("/bin/sh")
            .args(["-n", "-c", &text])
            .status()
            .unwrap();
        assert!(checked.success(), "a shell reads it");
    }

    #[test]
    fn it_is_written_for_its_owner_alone_and_opened_by_a_fixed_command() {
        let config = tempfile::tempdir().unwrap();
        let click = prepared(config.path(), Path::new("/bin/envai")).unwrap();
        let file = config.path().join("scan/watch.command");
        assert_eq!(click, format!("/usr/bin/open '{}'", file.display()));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            script("/bin/envai")
        );
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        std::fs::write(&file, "changed").unwrap();
        prepared(config.path(), Path::new("/bin/envai")).unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            script("/bin/envai"),
            "written anew"
        );
    }

    #[test]
    fn a_path_that_is_not_utf8_is_refused() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let config = tempfile::tempdir().unwrap();
        let envai = Path::new(OsStr::from_bytes(b"/bin/env\xffai"));
        assert!(prepared(config.path(), envai).is_err());
        assert!(
            !config.path().join("scan/watch.command").exists(),
            "nothing written"
        );
    }
}
