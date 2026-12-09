//! The line that heads a search and a `--show`: which Claude profile the
//! call spoke for and why, which other profiles of its account and which
//! Codex homes it read too. An agent reading the output knows whose
//! sessions it is looking at without knowing how envai chose them.

use std::path::{Path, PathBuf};

use super::scope::CallerWhy;
use crate::core::fsutil::tilde;

/// What the call read: the profile it speaks for (`caller`, and `why`),
/// the Claude profiles in scope and the Codex homes in scope.
pub struct Searched<'a> {
    pub caller: &'a Path,
    pub why: CallerWhy,
    pub claude: &'a [PathBuf],
    pub codex: &'a [PathBuf],
}

impl Searched<'_> {
    /// `searched: ~/.claude-work (this folder's profile), …`, paths as
    /// the person writes them from `home`.
    pub fn line(&self, home: &Path) -> String {
        let caller = tilde(self.caller, home);
        let mut parts = vec![match self.claude.iter().any(|p| p == self.caller) {
            true => format!("{caller} ({})", self.why.said()),
            false => format!("no Claude profile ({caller}, {}, is none)", self.why.said()),
        }];
        parts.extend(
            self.claude
                .iter()
                .filter(|p| *p != self.caller)
                .map(|p| format!("{} (same account)", tilde(p, home))),
        );
        parts.extend(
            self.codex
                .iter()
                .map(|p| format!("{} (Codex)", tilde(p, home))),
        );
        format!("searched: {}", parts.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_names_the_caller_and_why_then_the_rest_of_its_account() {
        let home = Path::new("/h");
        let (work, extra, codex) = (
            PathBuf::from("/h/.claude-work"),
            PathBuf::from("/h/.claude-extra"),
            PathBuf::from("/h/.codex"),
        );
        let alone = Searched {
            caller: &work,
            why: CallerWhy::Folder,
            claude: std::slice::from_ref(&work),
            codex: &[],
        };
        assert_eq!(
            alone.line(home),
            "searched: ~/.claude-work (this folder's profile)"
        );
        let claude = [extra.clone(), work.clone()];
        let codex = [codex];
        let all = Searched {
            caller: &work,
            why: CallerWhy::Terminal,
            claude: &claude,
            codex: &codex,
        };
        assert_eq!(
            all.line(home),
            "searched: ~/.claude-work (named by CLAUDE_CONFIG_DIR), \
             ~/.claude-extra (same account), ~/.codex (Codex)"
        );
        let missing = PathBuf::from("/elsewhere/c");
        let none = Searched {
            caller: &missing,
            why: CallerWhy::Default,
            claude: &[],
            codex: &[],
        };
        assert_eq!(
            none.line(home),
            "searched: no Claude profile (/elsewhere/c, the default profile, is none)"
        );
    }
}
