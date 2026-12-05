//! codeglance's hook in a Claude profile's settings: one command for the
//! events it answers, the way its README sets it up. Only its own entries
//! are added or taken out; every other hook and setting stays as written.

use crate::core::text::single_quoted;
use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

use super::NAME;
use crate::core::jsonc;

/// Claude's settings in a profile, where hooks are kept.
pub const SETTINGS: &str = "settings.json";
const HOOKS: &str = "hooks";
/// The event before a tool runs, the one that looks at which tool it is.
const PRE_TOOL: &str = "PreToolUse";
/// The events, the tools it looks at before they run, and how long each
/// may take in seconds (none: Claude's own limit).
const EVENTS: [(&str, Option<&str>, Option<u64>); 5] = [
    (PRE_TOOL, Some(PRE_TOOL_MATCHER), None),
    ("SessionStart", None, Some(60)),
    ("PostCompact", None, Some(10)),
    ("UserPromptSubmit", None, Some(30)),
    ("PostToolUse", None, Some(30)),
];
/// The reads and greps it guards, and its own tools: before a board call
/// it tells the server which subagent makes it.
const PRE_TOOL_MATCHER: &str = "Read|Bash|mcp__.*codeglance.*";
const HOOK_WORD: &str = "hook";
/// What a path may hold and still mean nothing to a shell.
const SAFE: &str = "/._-+@%:,";

/// Whether the settings run codeglance's hook at all.
pub fn has(settings: &str) -> bool {
    hooks_of(settings).is_ok_and(|hooks| {
        hooks
            .values()
            .filter_map(Value::as_array)
            .flatten()
            .any(|group| entries(group).any(is_ours))
    })
}

/// Whether codeglance's hook before a tool runs is there and looks at every
/// tool it guards, as this envai writes it.
pub fn is_whole(settings: &str) -> bool {
    let Ok(hooks) = hooks_of(settings) else {
        return false;
    };
    let groups = hooks.get(PRE_TOOL).and_then(Value::as_array);
    let mut ours = groups
        .into_iter()
        .flatten()
        .filter(|group| entries(group).any(is_ours))
        .peekable();
    ours.peek().is_some() && ours.all(|group| group["matcher"] == PRE_TOOL_MATCHER)
}

/// The settings with codeglance's hook, run as `program`, on every event.
pub fn with(settings: &str, program: &str) -> Result<String> {
    let mut hooks = without_ours(hooks_of(settings)?);
    for (event, matcher, timeout) in EVENTS {
        let command = format!("{} {HOOK_WORD}", quoted(program));
        let mut hook = json!({"type": "command", "command": command});
        if let Some(seconds) = timeout {
            hook["timeout"] = seconds.into();
        }
        let mut group = json!({ HOOKS: [hook] });
        if let Some(matcher) = matcher {
            group["matcher"] = matcher.into();
        }
        let groups = hooks.entry(event).or_insert_with(|| json!([]));
        match groups.as_array_mut() {
            Some(groups) => groups.push(group),
            None => bail!("the hooks of {event} in settings.json are not a list"),
        }
    }
    jsonc::with_value(settings, HOOKS, &Value::Object(hooks))
}

/// The settings with the hook as this envai writes it, where an older one
/// wrote it; unchanged where there is none.
pub fn current(settings: &str, program: &str) -> Result<String> {
    match has(settings) {
        true => with(settings, program),
        false => Ok(settings.to_owned()),
    }
}

/// The settings without codeglance's hook; what is left empty goes too.
pub fn without(settings: &str) -> Result<String> {
    let hooks = without_ours(hooks_of(settings)?);
    match hooks.is_empty() {
        true => jsonc::without(settings, HOOKS),
        false => jsonc::with_value(settings, HOOKS, &Value::Object(hooks)),
    }
}

fn hooks_of(settings: &str) -> Result<Map<String, Value>> {
    let Some(text) = jsonc::text_of(settings, HOOKS)? else {
        return Ok(Map::new());
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(hooks)) => Ok(hooks),
        _ => bail!("the hooks in settings.json are not an object envai can read"),
    }
}

fn without_ours(mut hooks: Map<String, Value>) -> Map<String, Value> {
    for groups in hooks.values_mut() {
        let Some(list) = groups.as_array_mut() else {
            continue;
        };
        for group in list.iter_mut() {
            if let Some(entries) = group.get_mut(HOOKS).and_then(Value::as_array_mut) {
                entries.retain(|entry| !is_ours(entry));
            }
        }
        list.retain(|group| {
            group
                .get(HOOKS)
                .and_then(Value::as_array)
                .is_none_or(|e| !e.is_empty())
        });
    }
    hooks.retain(|_, groups| groups.as_array().is_none_or(|list| !list.is_empty()));
    hooks
}

fn entries(group: &Value) -> impl Iterator<Item = &Value> {
    group
        .get(HOOKS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// `codeglance hook`, by whatever path the program is run, quoted or not.
fn is_ours(entry: &Value) -> bool {
    let command = entry["command"].as_str().unwrap_or_default().trim();
    let Some(program) = command.strip_suffix(HOOK_WORD) else {
        return false;
    };
    if !program.ends_with(char::is_whitespace) {
        return false;
    }
    let program = program.trim();
    let unquoted = program
        .strip_prefix('\'')
        .and_then(|inner| inner.strip_suffix('\''));
    let program = match unquoted {
        Some(inner) => inner,
        None if program.contains(char::is_whitespace) => return false,
        None => program,
    };
    program.rsplit('/').next() == Some(NAME)
}

/// `program` as the shell Claude runs the command in reads it: quoted when
/// anything in it would mean something to that shell.
fn quoted(program: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || SAFE.contains(c);
    match !program.is_empty() && program.chars().all(plain) {
        true => program.to_owned(),
        false => single_quoted(program),
    }
}
