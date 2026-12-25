//! Codex runs a command from `hooks.json` only once the person trusted it
//! with /hooks in Codex. It keeps that in `config.toml` beside it, under
//! `hooks.state."<file>:<event>:<group>:<entry>"` with a `trusted_hash`.
//! envai cannot work the hash out, so an entry changed after it was trusted
//! counts as trusted still; one never trusted is told.

use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use super::hooks::{self, CODEX};
use crate::core::plain_file;

/// Codex's settings in its home.
const CONFIG: &str = "config.toml";
const HOOKS: &str = "hooks";
const STATE: &str = "state";
const TRUSTED: &str = "trusted_hash";

/// What the person is told while Codex waits.
pub const ASK: &str = "Codex waits for your OK: type /hooks in Codex";

/// Whether codeglance's entries in the Codex home `home` wait for /hooks.
pub fn waiting(home: &Path) -> bool {
    let file = home.join(CODEX.name);
    let ours = hooks::positions(&plain_file::text(&file).unwrap_or_default());
    if ours.is_empty() {
        return false;
    }
    let config = plain_file::text(&home.join(CONFIG)).unwrap_or_default();
    let state = config.parse::<Table>().ok().and_then(state_of);
    let names = names_of(&file);
    ours.iter().any(|(event, group, entry)| {
        let event = snake(event);
        !names.iter().any(|name| {
            let key = format!("{}:{event}:{group}:{entry}", name.display());
            state
                .as_ref()
                .and_then(|state| state.get(&key))
                .and_then(|entry| entry.get(TRUSTED))
                .is_some_and(Value::is_str)
        })
    })
}

fn state_of(mut config: Table) -> Option<Table> {
    match config.remove(HOOKS)? {
        Value::Table(mut hooks) => match hooks.remove(STATE)? {
            Value::Table(state) => Some(state),
            _ => None,
        },
        _ => None,
    }
}

/// The file as written and as the file system names it: Codex may have
/// trusted it by either.
fn names_of(file: &Path) -> Vec<PathBuf> {
    let mut names = vec![file.to_path_buf()];
    if let Ok(real) = fs::canonicalize(file)
        && real != file
    {
        names.push(real);
    }
    names
}

/// `PreToolUse` as Codex writes it in a key: `pre_tool_use`.
fn snake(event: &str) -> String {
    let mut out = String::new();
    for (at, c) in event.char_indices() {
        if c.is_uppercase() && at > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}
