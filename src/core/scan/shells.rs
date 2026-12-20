//! Which shells read `[[ ... ]]` and `(( ... ))` as a condition. One that
//! does not, such as the `sh` of Debian, takes them for commands, and runs
//! what stands after an `||` inside.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Whether the shell that reads a line knows conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shells {
    /// The shell the line is given to does.
    pub now: bool,
    /// The `sh` of this computer does.
    pub sh: bool,
}

/// A condition and a sum that hold, and fail where they are commands.
const PROBE: &str = "[[ a == a && b == b ]] && (( 1 && 1 ))";

impl Shells {
    /// For a line an agent starts here: by `sh`, or the person's own shell.
    pub fn here() -> Self {
        static HERE: OnceLock<Shells> = OnceLock::new();
        *HERE.get_or_init(|| {
            let own = std::env::var("SHELL").unwrap_or_default();
            Self::with(knows(Path::new("/bin/sh")), &own)
        })
    }

    fn with(sh: bool, own: &str) -> Self {
        let here = Self { now: sh, sh };
        Self {
            now: sh && (own.is_empty() || here.given_to(own).now),
            sh,
        }
    }

    /// For a line given to `program`, a shell by its name or path.
    pub fn given_to(self, program: &str) -> Self {
        let now = match program.rsplit('/').next().unwrap_or(program) {
            "bash" | "zsh" | "ksh" => true,
            "sh" => self.sh,
            _ => false,
        };
        Self { now, ..self }
    }
}

/// Asks the shell itself: `sh` is another one on each system. One that
/// cannot be asked counts as one that does not know.
fn knows(shell: &Path) -> bool {
    Command::new(shell)
        .args(["-c", PROBE])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_is_known_by_what_it_does_or_by_its_name() {
        assert!(!knows(Path::new("/no/such/shell")));
        assert!(!knows(Path::new("/usr/bin/false")) && !knows(Path::new("/bin/false")));
        assert!(knows(Path::new("/bin/bash")));
        for (sh, own, now) in [
            (true, "", true),
            (true, "/bin/zsh", true),
            (true, "/bin/sh", true),
            (true, "/usr/bin/fish", false),
            (true, "/bin/dash", false),
            (false, "/bin/bash", false),
            (false, "", false),
        ] {
            assert_eq!(Shells::with(sh, own), Shells { now, sh }, "{sh} {own}");
        }
        let debian = Shells {
            now: false,
            sh: false,
        };
        assert!(debian.given_to("/bin/bash").now && !debian.given_to("sh").now);
        assert!(!debian.given_to("bash").given_to("sh").now);
    }
}
