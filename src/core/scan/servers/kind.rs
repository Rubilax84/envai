//! What a file of servers is beside that, told by its path alone: whoever
//! asks, with nothing known of what led to it, is told the same.

use std::path::Path;

/// Claude's own state: its servers, and all it keeps of a person's projects.
const STATE: &str = ".claude.json";
/// A project's servers and a plugin's, which may hold them with nothing
/// around them.
const BARE: &str = ".mcp.json";
/// The files that hold servers and nothing else.
const LISTS: [&str; 3] = [BARE, "managed-mcp.json", "mcp_config.json"];
/// The folders an agent may read any file of: no agent keeps its state there.
const READ: [&str; 6] = ["skills", "plugins", "commands", "agents", "rules", "hooks"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An agent's own: it grows by itself, and only its servers are read.
    State,
    /// Servers, and read as any text beside.
    List,
}

/// None for a file of another name.
pub fn kind(path: &Path) -> Option<Kind> {
    let name = path.file_name()?.to_str()?;
    match name {
        STATE if is_in_read(path) => Some(Kind::List),
        STATE => Some(Kind::State),
        _ => LISTS.contains(&name).then_some(Kind::List),
    }
}

pub fn is_config(path: &Path) -> bool {
    kind(path).is_some()
}

/// Whether the servers of `path` are found with nothing around them too.
pub fn may_be_bare(path: &Path) -> bool {
    path.ends_with(BARE)
}

/// Whether an agent may come to read all of a file by the name `path`: it
/// is one of a skill or the like, or by its name no file of servers.
pub fn is_read_as_text(path: &Path) -> bool {
    is_in_read(path) || !is_config(path)
}

/// In any case, as a disk may not tell one from another.
fn is_in_read(path: &Path) -> bool {
    let above = path.parent().into_iter().flat_map(Path::iter);
    let mut above = above.filter_map(|folder| folder.to_str());
    above.any(|folder| READ.iter().any(|it| folder.eq_ignore_ascii_case(it)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_files_of_servers_are_read_as_such() {
        for (path, is) in [
            (".claude.json", Some(Kind::State)),
            ("/h/.claude/.claude.json", Some(Kind::State)),
            ("/h/.agents/.claude.json", Some(Kind::State)),
            ("/h/.claude/skills/a/.claude.json", Some(Kind::List)),
            ("/h/Plugins/a/b/.claude.json", Some(Kind::List)),
            ("/p/.mcp.json", Some(Kind::List)),
            ("/h/.gemini/config/mcp_config.json", Some(Kind::List)),
            ("/etc/claude-code/managed-mcp.json", Some(Kind::List)),
            ("settings.json", None),
            ("/p/claude.json", None),
            ("/p/mcp.json", None),
            ("/", None),
        ] {
            assert_eq!(kind(Path::new(path)), is, "{path}");
            assert_eq!(is_config(Path::new(path)), is.is_some(), "{path}");
        }
    }

    #[test]
    fn a_name_an_agent_reads_all_of_is_told_from_one_of_servers() {
        for (path, is) in [
            ("/p/.mcp.json", false),
            ("/h/.claude.json", false),
            ("/p/notes.md", true),
            ("/h/.claude/skills/a/.mcp.json", true),
            ("/h/.claude/rules/.claude.json", true),
        ] {
            assert_eq!(is_read_as_text(Path::new(path)), is, "{path}");
        }
    }
}
