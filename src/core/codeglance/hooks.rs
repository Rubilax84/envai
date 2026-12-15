//! codeglance's hook in an agent's hook file: Claude's `settings.json` or
//! Codex's `hooks.json`, one command for the events it answers there, the
//! way its README sets it up. Only its own entries
//! are added or taken out; every other hook and setting stays as written.

use anyhow::Result;

use super::NAME;
use crate::core::agent::AgentKind;
use crate::core::hooks::{Event, Hooked};

/// Claude's settings in a profile, where hooks are kept.
pub use crate::core::hooks::SETTINGS;
/// Codex's hooks in its home, beside `config.toml`.
const CODEX_HOOKS: &str = "hooks.json";
/// The event before a tool runs, the one that looks at which tool it is.
const PRE_TOOL: &str = "PreToolUse";
/// The reads and greps it guards, its own tools (before a board call it
/// tells the server which subagent makes it) and the edit tools, where it
/// claims a file before the session first changes it.
const CLAUDE_PRE_TOOL_MATCHER: &str =
    "Read|Bash|Edit|MultiEdit|Write|NotebookEdit|mcp__.*codeglance.*";
/// Codex edits through `apply_patch`, which no matcher here names: the hook
/// answers it by itself, so the edit tools are not in Codex's matcher.
const CODEX_PRE_TOOL_MATCHER: &str = "Read|Bash|mcp__.*codeglance.*";
const HOOK_WORD: &str = "hook";

const CLAUDE_EVENTS: [Event; 7] = [
    (PRE_TOOL, Some(CLAUDE_PRE_TOOL_MATCHER), None),
    ("SessionStart", None, Some(60)),
    ("SessionEnd", None, Some(10)),
    ("SubagentStart", None, Some(10)),
    ("PostCompact", None, Some(10)),
    ("UserPromptSubmit", None, Some(30)),
    ("PostToolUse", None, Some(30)),
];

/// Codex runs the same command on the events it shares with Claude; after
/// a compaction it has no summary for codeglance to keep.
const CODEX_EVENTS: [Event; 4] = [
    (PRE_TOOL, Some(CODEX_PRE_TOOL_MATCHER), None),
    ("SessionStart", None, Some(60)),
    ("UserPromptSubmit", None, Some(30)),
    ("PostToolUse", None, Some(30)),
];

/// Where an agent keeps its hooks, relative to its home, and the events
/// codeglance answers there.
pub struct HookFile {
    pub name: &'static str,
    hooked: Hooked,
}

pub const CLAUDE: HookFile = HookFile {
    name: SETTINGS,
    hooked: Hooked {
        file: SETTINGS,
        program_name: NAME,
        word: HOOK_WORD,
        events: &CLAUDE_EVENTS,
        guarded: true,
    },
};

pub const CODEX: HookFile = HookFile {
    name: CODEX_HOOKS,
    hooked: Hooked {
        file: CODEX_HOOKS,
        program_name: NAME,
        word: HOOK_WORD,
        events: &CODEX_EVENTS,
        guarded: true,
    },
};

impl HookFile {
    /// The agent's hook file; none for one without hooks codeglance answers.
    pub fn of(agent: AgentKind) -> Option<&'static HookFile> {
        match agent {
            AgentKind::Claude => Some(&CLAUDE),
            AgentKind::Codex => Some(&CODEX),
            AgentKind::Antigravity => None,
        }
    }

    /// The file with codeglance's hook, run as `program`, on every event.
    pub fn with(&self, settings: &str, program: &str) -> Result<String> {
        self.hooked.with(settings, program)
    }

    /// The file with the hook as this envai writes it, where an older one
    /// wrote it; unchanged where there is none.
    pub fn current(&self, settings: &str, program: &str) -> Result<String> {
        self.hooked.current(settings, program)
    }
}

/// Whether the settings run codeglance's hook at all.
pub fn has(settings: &str) -> bool {
    CLAUDE.hooked.has(settings)
}

/// The events of Claude's codeglance hook that are missing or look at fewer
/// tools than this envai writes; none where the hook is whole.
pub fn gaps(settings: &str) -> Vec<&'static str> {
    CLAUDE.hooked.gaps(settings)
}

/// Whether codeglance's hook is whole, every event of it there, as this envai writes it.
pub fn is_whole(settings: &str) -> bool {
    gaps(settings).is_empty()
}

/// Where codeglance's entries stand: each one's event, the place of its
/// group in that event's list and its own place in the group.
pub fn positions(settings: &str) -> Vec<(String, usize, usize)> {
    CLAUDE.hooked.positions(settings)
}

/// The settings without codeglance's hook; what is left empty goes too.
pub fn without(settings: &str) -> Result<String> {
    CLAUDE.hooked.without(settings)
}
