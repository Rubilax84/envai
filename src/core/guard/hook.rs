//! The guard's own entry in each agent's hook file: it runs before a call
//! that runs a command or writes to a file, and is told of it on stdin.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::json;

use crate::core::agent::AgentKind;
use crate::core::hooks::{Event, Hooked, SETTINGS};
use crate::core::jsonc;
use crate::core::text::single_quoted;

const BEFORE: &str = "PreToolUse";
/// Far more than a look takes; past it the agent goes on without one.
const SECONDS: u64 = 5;

const CLAUDE_EVENTS: [Event; 1] = [(
    BEFORE,
    Some("Bash|Write|Edit|MultiEdit|NotebookEdit"),
    Some(SECONDS),
)];
const CODEX_EVENTS: [Event; 1] = [(BEFORE, Some("Bash|apply_patch"), Some(SECONDS))];

const CLAUDE: Hooked = Hooked {
    file: SETTINGS,
    program_name: "envai",
    word: "guard --event claude",
    events: &CLAUDE_EVENTS,
    guarded: true,
};
const CODEX: Hooked = Hooked {
    file: "hooks.json",
    word: "guard --event codex",
    events: &CODEX_EVENTS,
    ..CLAUDE
};

/// Antigravity's hooks for every folder, by names of their own.
const ANTIGRAVITY_FILE: &str = ".gemini/config/hooks.json";
const ANTIGRAVITY_NAME: &str = "envai-guard";
const ANTIGRAVITY_TOOLS: &str = "run_command|write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content";

/// What Antigravity must be answered; it takes silence for a failure. It
/// says nothing of the call, which goes on as it would have.
pub const ANTIGRAVITY_ANSWER: &str = "{}";

/// The file `agent` reads its hooks from, for the profile at `profile`.
pub fn file(agent: AgentKind, profile: &Path, home: &Path) -> PathBuf {
    match hooked(agent) {
        Some(hooked) => profile.join(hooked.file),
        None => home.join(ANTIGRAVITY_FILE),
    }
}

/// `settings`, the text of that file, with the guard run as `program`.
pub fn with(agent: AgentKind, settings: &str, program: &str) -> Result<String> {
    if let Some(hooked) = hooked(agent) {
        return hooked.with(settings, program);
    }
    let program = single_quoted(program);
    let command = format!(
        "command -v {program} >/dev/null 2>&1 || {{ echo '{ANTIGRAVITY_ANSWER}'; exit 0; }}; \
         exec {program} guard --event antigravity"
    );
    let hook = json!({"type": "command", "command": command, "timeout": SECONDS});
    let entry = json!({BEFORE: [{"matcher": ANTIGRAVITY_TOOLS, "hooks": [hook]}]});
    jsonc::with_value(settings, ANTIGRAVITY_NAME, &entry)
}

/// `settings` without the guard; unchanged where it is not there.
pub fn without(agent: AgentKind, settings: &str) -> Result<String> {
    match hooked(agent) {
        _ if !is_on(agent, settings) => Ok(settings.to_owned()),
        Some(hooked) => hooked.without(settings),
        None => jsonc::without(settings, ANTIGRAVITY_NAME),
    }
}

pub fn is_on(agent: AgentKind, settings: &str) -> bool {
    match hooked(agent) {
        Some(hooked) => hooked.has(settings),
        None => jsonc::text_of(settings, ANTIGRAVITY_NAME).is_ok_and(|entry| entry.is_some()),
    }
}

fn hooked(agent: AgentKind) -> Option<&'static Hooked> {
    match agent {
        AgentKind::Claude => Some(&CLAUDE),
        AgentKind::Codex => Some(&CODEX),
        AgentKind::Antigravity => None,
    }
}

#[cfg(test)]
mod tests;
