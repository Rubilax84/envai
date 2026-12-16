//! Codex: the top-level key `approval_policy = "on-request"` of
//! `config.toml` lets it ask before it acts outside its sandbox; without it
//! the default profile runs with such requests off. A key of that name in a
//! table (`[profiles.x]`) is that table's, never the one read or written
//! here. The line is edited as text (see `toml_lines`) and read back.

use anyhow::{Result, anyhow, bail};
use toml::{Table, Value};

use super::{Policy, Seen};
use crate::core::agent::AskPolicy;
use crate::core::codex::{CONFIG_FILE, Codex};
use crate::core::toml_lines::{self, Lines};

const KEY: &str = "approval_policy";
const ON_REQUEST: &str = "on-request";

fn table_of(text: &str) -> Result<Table> {
    toml_lines::parse(text, CONFIG_FILE)
}

/// What the file holds for `Policy::Ask`.
fn word_of(policy: Policy) -> &'static str {
    match policy {
        Policy::Ask => ON_REQUEST,
    }
}

fn seen_of(value: Option<&Value>) -> Seen {
    match value {
        None => Seen::Usual,
        Some(Value::String(word)) if word == ON_REQUEST => Seen::Set(Policy::Ask),
        Some(Value::String(word)) => Seen::Other(word.clone()),
        // A table of rules, a number: what Codex reads but envai does not.
        Some(other) => Seen::Other(format!("{} value", other.type_str())),
    }
}

fn left_as_it_is() -> anyhow::Error {
    anyhow!("{CONFIG_FILE} was left as it is: envai could not change just that one line of it")
}

/// `changed`, once it is checked to differ from `before` in the root key
/// alone and to hold `want` there.
fn checked(before: &str, changed: String, want: Option<Policy>) -> Result<String> {
    let mut was = table_of(before)?;
    // What envai's own line breaks is its failure, not the person's file.
    let Ok(mut after) = table_of(&changed) else {
        return Err(left_as_it_is());
    };
    let wanted = want.map(Seen::Set);
    let held = seen_of(after.get(KEY));
    if wanted.unwrap_or(Seen::Usual) != held || {
        was.remove(KEY);
        after.remove(KEY);
        was != after
    } {
        return Err(left_as_it_is());
    }
    Ok(changed)
}

impl AskPolicy for Codex {
    fn policy_file(&self) -> &'static str {
        CONFIG_FILE
    }

    fn with_policy(&self, text: &str, policy: Option<Policy>) -> Result<String> {
        let before = table_of(text)?;
        let lines = Lines::of(text);
        let root = lines.root();
        let changed = match policy {
            Some(policy) if seen_of(before.get(KEY)) == Seen::Set(policy) => return Ok(text.into()),
            Some(policy) => lines.put(&root, KEY, &format!("\"{}\"", word_of(policy))),
            None => match lines.key_in(&root, KEY) {
                Some(at) => lines.without(at),
                None if before.contains_key(KEY) => {
                    bail!(
                        "{CONFIG_FILE} still contains {KEY} in a form envai cannot remove. The file was left unchanged."
                    )
                }
                None => return Ok(text.into()),
            },
        };
        checked(text, changed, policy)
    }

    fn policy_of(&self, text: &str) -> Result<Seen> {
        Ok(seen_of(table_of(text)?.get(KEY)))
    }
}
