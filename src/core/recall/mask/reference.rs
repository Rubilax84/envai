//! A shell parameter reference where a value would stand: `$NAME`,
//! `${NAME}`, `${NAME:-default}`. It says where the value comes from, not
//! what it is, so it is kept; only a default written into it is masked
//! (`${DB_PASSWORD:-[masked]}`). A reference followed by more of the value
//! (`$HOME/x`, `${A}b`) is not one: the value is judged whole.
//!
//! A command's output (`$(gh auth token)`, `` `cat key` ``) is no secret
//! written down either: its opening is kept and the command in it is read
//! on like any other text, so a secret inside is still masked.

use super::value::is_unquoted_value_char;
use super::{Found, MASKED, scan_capped};

const OPEN: &str = "${";
const CLOSE: u8 = b'}';

/// What opens a command whose output stands for the value.
const SUBSTITUTIONS: &[&str] = &["$(", "`"];

/// What may stand between a name and its default: `${NAME:-default}`.
const OPERATORS: &[&str] = &[":-", ":=", ":?", ":+", "-", "=", "?", "+"];

/// The reference at `pos`, written after the text from `from`.
pub(super) fn try_reference(text: &str, from: usize, pos: usize) -> Found {
    if let Some(open) = SUBSTITUTIONS.iter().find(|s| text[pos..].starts_with(**s)) {
        let end = pos + open.len();
        return Some((text[from..end].to_owned(), end));
    }
    let (braced, name_end) = name_at(text, pos)?;
    let bytes = text.as_bytes();
    let (kept_end, default, end) = match braced {
        true => braced_end(text, name_end)?,
        false => (name_end, false, name_end),
    };
    if bytes.get(end).is_some_and(|&b| is_unquoted_value_char(b)) {
        return None;
    }
    let shown = if default { MASKED } else { "" };
    let close = if braced { "}" } else { "" };
    Some((format!("{}{shown}{close}", &text[from..kept_end]), end))
}

/// Whether what `try_reference` kept opens a command whose output is the
/// value: the command is read on from there.
pub(super) fn opens_a_command(kept: &str) -> bool {
    SUBSTITUTIONS.iter().any(|open| kept.ends_with(open))
}

/// Where a whole reference without a default (`$NAME`, `${NAME}`) that
/// starts at `pos` ends: a credential that is one is kept
/// (`Bearer $TOKEN`, `https://oauth2:$GITLAB_TOKEN@host`).
fn plain_reference_end(text: &str, pos: usize) -> Option<usize> {
    let (braced, name_end) = name_at(text, pos)?;
    match braced {
        true => (text.as_bytes().get(name_end) == Some(&CLOSE)).then_some(name_end + 1),
        false => Some(name_end),
    }
}

/// Whether the credential from `start` to `end` only says where the secret
/// comes from: a whole reference without a default, or a command's output.
pub(super) fn stands_for_value(text: &str, start: usize, end: usize) -> bool {
    plain_reference_end(text, start) == Some(end)
        || SUBSTITUTIONS
            .iter()
            .any(|open| text[start..].starts_with(open))
}

/// `$NAME` or `${NAME` at `pos`: whether it is braced, and where the name
/// ends.
fn name_at(text: &str, pos: usize) -> Option<(bool, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(pos) != Some(&b'$') {
        return None;
    }
    let braced = text[pos..].starts_with(OPEN);
    let name_start = pos + if braced { OPEN.len() } else { 1 };
    let name_end = scan_capped(text, name_start, |b| b.is_ascii_alphanumeric() || b == b'_')?;
    let named = name_end > name_start && !bytes[name_start].is_ascii_digit();
    named.then_some((braced, name_end))
}

/// Past `}` after a braced name: where the kept text ends, whether a
/// default follows the name, and where the reference ends.
fn braced_end(text: &str, name_end: usize) -> Option<(usize, bool, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(name_end) == Some(&CLOSE) {
        return Some((name_end, false, name_end + 1));
    }
    let operator = OPERATORS
        .iter()
        .find(|op| text[name_end..].starts_with(**op))?;
    let default_start = name_end + operator.len();
    let close = default_start
        + bytes[default_start..]
            .iter()
            .position(|&b| matches!(b, CLOSE | b'\n' | b'\r'))?;
    (bytes[close] == CLOSE).then_some((default_start, close > default_start, close + 1))
}
