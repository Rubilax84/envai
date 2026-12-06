//! Entries a program keeps in an agent's hook file (Claude's `settings.json`
//! or Codex's `hooks.json`). Only the program's own entries are added or
//! taken out; every other hook and setting stays as written, comments included.

use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

use crate::core::jsonc;
use crate::core::text::single_quoted;

/// Claude's settings in a profile, where hooks are kept.
pub const SETTINGS: &str = "settings.json";
const HOOKS: &str = "hooks";
/// What a path may hold and still mean nothing to a shell.
const SAFE: &str = "/._-+@%:,";

/// An event, the tools it looks at before they run, and how long it may
/// take in seconds (none: the agent's own limit).
pub type Event = (&'static str, Option<&'static str>, Option<u64>);

/// One program's entries in an agent's hook file.
pub struct Hooked {
    pub file: &'static str,
    pub program_name: &'static str,
    pub word: &'static str,
    pub events: &'static [Event],
}

impl Hooked {
    /// The file with this program's entries, run as `program`, on every event.
    pub fn with(&self, settings: &str, program: &str) -> Result<String> {
        let mut hooks = self.without_ours(hooks_of(settings)?);
        let command = format!("{} {}", quoted(program), self.word);
        for (event, matcher, timeout) in self.events {
            let mut hook = json!({"type": "command", "command": command});
            if let Some(seconds) = timeout {
                hook["timeout"] = (*seconds).into();
            }
            let mut group = json!({ HOOKS: [hook] });
            if let Some(matcher) = matcher {
                group["matcher"] = (*matcher).into();
            }
            let groups = hooks.entry(*event).or_insert_with(|| json!([]));
            match groups.as_array_mut() {
                Some(groups) => groups.push(group),
                None => bail!("the hooks of {event} in {} are not a list", self.file),
            }
        }
        jsonc::with_value(settings, HOOKS, &Value::Object(hooks))
    }

    /// The file with these entries as this envai writes them, where an older
    /// one wrote them; unchanged where there are none.
    pub fn current(&self, settings: &str, program: &str) -> Result<String> {
        match self.has(settings) {
            true => self.with(settings, program),
            false => Ok(settings.to_owned()),
        }
    }

    /// Whether the settings run this program's entries at all.
    pub fn has(&self, settings: &str) -> bool {
        hooks_of(settings).is_ok_and(|hooks| {
            hooks
                .values()
                .filter_map(Value::as_array)
                .flatten()
                .any(|group| entries(group).any(|entry| self.is_ours(entry)))
        })
    }

    /// Whether this program has entries on `event` and every one of them uses
    /// `matcher`.
    pub fn is_matching(&self, settings: &str, event: &str, matcher: &str) -> bool {
        let Ok(hooks) = hooks_of(settings) else {
            return false;
        };
        let groups = hooks.get(event).and_then(Value::as_array);
        let mut ours = groups
            .into_iter()
            .flatten()
            .filter(|group| entries(group).any(|entry| self.is_ours(entry)))
            .peekable();
        ours.peek().is_some() && ours.all(|group| group["matcher"] == matcher)
    }

    /// Where this program's entries stand: each one's event, the place of its
    /// group in that event's list and its own place in the group.
    pub fn positions(&self, settings: &str) -> Vec<(String, usize, usize)> {
        let Ok(hooks) = hooks_of(settings) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (event, groups) in &hooks {
            let groups = groups.as_array().into_iter().flatten();
            for (group_at, group) in groups.enumerate() {
                for (entry_at, entry) in entries(group).enumerate() {
                    if self.is_ours(entry) {
                        found.push((event.clone(), group_at, entry_at));
                    }
                }
            }
        }
        found
    }

    /// The settings without this program's entries; what is left empty goes too.
    pub fn without(&self, settings: &str) -> Result<String> {
        let hooks = self.without_ours(hooks_of(settings)?);
        match hooks.is_empty() {
            true => jsonc::without(settings, HOOKS),
            false => jsonc::with_value(settings, HOOKS, &Value::Object(hooks)),
        }
    }

    fn without_ours(&self, mut hooks: Map<String, Value>) -> Map<String, Value> {
        for groups in hooks.values_mut() {
            let Some(list) = groups.as_array_mut() else {
                continue;
            };
            for group in list.iter_mut() {
                if let Some(entries) = group.get_mut(HOOKS).and_then(Value::as_array_mut) {
                    entries.retain(|entry| !self.is_ours(entry));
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

    /// `<program> <word>`, by whatever path the program is run, quoted or not.
    fn is_ours(&self, entry: &Value) -> bool {
        let command = entry["command"].as_str().unwrap_or_default().trim();
        let Some(program) = command.strip_suffix(self.word) else {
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
        program.rsplit('/').next() == Some(self.program_name)
    }
}

fn hooks_of(settings: &str) -> Result<Map<String, Value>> {
    let Some(text) = jsonc::text_of(settings, HOOKS)? else {
        return Ok(Map::new());
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(hooks)) => Ok(hooks),
        _ => bail!("the hooks there are not an object envai can read"),
    }
}

fn entries(group: &Value) -> impl Iterator<Item = &Value> {
    group
        .get(HOOKS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// `program` as the shell the agent runs the command in reads it: quoted when
/// anything in it would mean something to that shell.
fn quoted(program: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || SAFE.contains(c);
    match !program.is_empty() && program.chars().all(plain) {
        true => program.to_owned(),
        false => single_quoted(program),
    }
}
