//! What an agent does with one call of a tool: runs a command, writes to
//! files, or calls a tool of an MCP server. Each agent names its tools and their fields in its own way; past
//! this file there is one.

use serde_json::Value;

use super::outward::mcp::Called;
use crate::core::agent::AgentKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Runs(String),
    Writes(Vec<String>),
    /// Of all it is given only who gets it is kept.
    Calls(Called),
}

/// Fields that hold a command, of every agent's shell tools.
const COMMAND: [&str; 3] = ["command", "cmd", "CommandLine"];
/// Fields that hold the path of the file a tool writes to.
const FILE: [&str; 4] = ["file_path", "notebook_path", "Path", "TargetFile"];
const CLAUDE_SHELLS: [&str; 2] = ["Bash", "Monitor"];
const CLAUDE_EDITORS: [&str; 4] = ["Write", "Edit", "MultiEdit", "NotebookEdit"];
/// `Bash` is what Codex calls its shell to a hook, the rest what it calls it
/// in its transcripts.
const CODEX_SHELLS: [&str; 5] = [
    "Bash",
    "exec_command",
    "shell",
    "shell_command",
    "local_shell",
];
const PATCH: &str = "apply_patch";
const ANTIGRAVITY_SHELL: &str = "run_command";
const ANTIGRAVITY_EDITORS: [&str; 5] = [
    "write_file",
    "edit_file",
    "write_to_file",
    "replace_file_content",
    "multi_replace_file_content",
];
/// The lines of a patch that name a file it writes to or takes away.
const PATCHED: [&str; 4] = [
    "*** Add File: ",
    "*** Update File: ",
    "*** Delete File: ",
    "*** Move to: ",
];

impl Act {
    /// What a call of `tool` with `input` does; none for a tool that does
    /// none of these, or one that does not say what.
    pub fn of(agent: AgentKind, tool: &str, input: &Value) -> Option<Self> {
        let (shells, editors): (&[&str], &[&str]) = match agent {
            AgentKind::Claude => (&CLAUDE_SHELLS, &CLAUDE_EDITORS),
            AgentKind::Codex => (&CODEX_SHELLS, &[]),
            AgentKind::Antigravity => (&[ANTIGRAVITY_SHELL], &ANTIGRAVITY_EDITORS),
        };
        if shells.contains(&tool) {
            return COMMAND
                .iter()
                .find_map(|name| command(&input[*name]))
                .map(Self::Runs);
        }
        if editors.contains(&tool) {
            let path = FILE.iter().find_map(|name| said(&input[*name]))?;
            return Some(Self::Writes(vec![path]));
        }
        if agent == AgentKind::Codex && tool == PATCH {
            let body = input.as_str().or_else(|| input["command"].as_str());
            return patched(body.or_else(|| input["input"].as_str())?);
        }
        match agent {
            AgentKind::Claude | AgentKind::Codex => Called::of(tool, input).map(Self::Calls),
            // It does not tell a hook of these in a way that is known.
            AgentKind::Antigravity => None,
        }
    }
}

/// A field's text. Antigravity writes it as JSON once more, in quotes.
pub fn said(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let quoted = text
        .starts_with('"')
        .then(|| serde_json::from_str(text).ok());
    Some(quoted.flatten().unwrap_or_else(|| text.to_owned()))
}

/// A command as text; one given as a list of words is its last where a shell
/// is given it (`["bash", "-lc", "..."]`), else all of them.
fn command(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(_) => said(value)?,
        Value::Array(words) => {
            let words: Vec<&str> = words.iter().filter_map(Value::as_str).collect();
            match words[..] {
                [_, "-c" | "-lc", script] => script.to_owned(),
                _ => words.join(" "),
            }
        }
        _ => return None,
    };
    (!text.trim().is_empty()).then_some(text)
}

fn patched(body: &str) -> Option<Act> {
    let named = |line: &str| {
        let path = PATCHED.iter().find_map(|head| line.strip_prefix(head))?;
        Some(path.trim().to_owned())
    };
    let files: Vec<String> = body.lines().filter_map(named).collect();
    (!files.is_empty()).then_some(Act::Writes(files))
}

#[cfg(test)]
mod tests;
