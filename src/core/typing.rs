use super::shell::Terminal;

/// What typing `claude` does in a nested folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typing {
    Works,
    WorksInNewTerminals,
    OpensAnother,
}

/// Makes `claude` folder-aware. A terminal it cannot set up is no reason to
/// fail: `claude-nest run` works in any.
pub fn set_up(terminal: Option<&Terminal>, allowed: bool) -> Typing {
    match terminal {
        Some(terminal) if terminal.is_hooked() => Typing::Works,
        Some(terminal) if allowed && terminal.add_hook().is_ok() => Typing::WorksInNewTerminals,
        _ => Typing::OpensAnother,
    }
}
