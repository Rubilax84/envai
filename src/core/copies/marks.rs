//! Which files of a change deserve a look of their own before they are
//! taken: those that run by themselves, and those an agent or an editor
//! starts from.

use std::path::Path;

use crate::core::scan::autorun::{Role, role_of};

/// Folders an agent or an editor takes settings, hooks and skills from.
const FOLDERS: [&str; 8] = [
    ".agents", ".claude", ".codex", ".cursor", ".envai", ".gemini", ".idea", ".vscode",
];
/// Files an agent reads as instructions, or starts servers from.
const FILES: [&str; 6] = [
    ".mcp.json",
    "agents.md",
    "agents.override.md",
    "claude.local.md",
    "claude.md",
    "gemini.md",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Runs by itself once somebody tests, builds or enters the folder.
    Runs(Role),
    /// What an agent or an editor starts from.
    Obeyed,
}

/// Case is let go, as a Mac's disk does.
pub fn mark_of(path: &Path) -> Option<Mark> {
    let lower = |name: &std::ffi::OsStr| name.to_string_lossy().to_lowercase();
    let within = path.iter().any(|part| FOLDERS.contains(&&*lower(part)));
    let named = path
        .file_name()
        .is_some_and(|name| FILES.contains(&&*lower(name)));
    match within || named {
        true => Some(Mark::Obeyed),
        false => role_of(path).map(Mark::Runs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_runs_and_what_is_obeyed_is_marked_and_the_rest_is_not() {
        let mark = |path: &str| mark_of(Path::new(path));
        assert_eq!(mark("web/package.json"), Some(Mark::Runs(Role::Installs)));
        assert_eq!(mark("sub/Claude.md"), Some(Mark::Obeyed));
        assert_eq!(mark(".VSCode/tasks.json"), Some(Mark::Obeyed));
        assert_eq!(mark("a/.claude/skills/x/SKILL.md"), Some(Mark::Obeyed));
        assert_eq!(mark("src/main.rs"), None);
        assert_eq!(mark("claude/notes.md"), None);
    }
}
