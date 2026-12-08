//! A shell parameter reference where a value would stand: `$NAME`,
//! `${NAME}`, `${NAME:-default}`. It says where the value comes from, not
//! what it is, so it is kept; only a default written into it is masked
//! (`${DB_PASSWORD:-[masked]}`). A reference followed by more of the value
//! (`$HOME/x`, `${A}b`) is not one: the value is judged whole. A backtick
//! after it closes a code span, as a quote does (`` `${TOKEN}` ``).
//!
//! A command's output (`$(gh auth token)`, `` `cat key` ``) is no secret
//! written down either: its opening is kept and the command in it is read
//! on like any other text, so a secret inside is still masked. A backtick
//! opens a command only when a program's name and a blank follow it
//! (`backtick_runs_a_command`); otherwise it is markdown's code span, and
//! what it holds is a value like any quoted one (`` `Winter2026!x` ``).

use super::value::is_unquoted_value_char;
use super::{Found, MASKED, scan_capped};

const OPEN: &str = "${";
const CLOSE: u8 = b'}';

/// What opens a command whose output stands for the value.
const COMMAND: &str = "$(";
const BACKTICK: &str = "`";
/// Ends a reference as a closing quote does: `` `${TOKEN}` ``.
const BACKTICK_BYTE: u8 = b'`';

/// What may stand between a name and its default: `${NAME:-default}`.
const OPERATORS: &[&str] = &[":-", ":=", ":?", ":+", "-", "=", "?", "+"];

/// The reference at `pos`, written after the text from `from`.
pub(super) fn try_reference(text: &str, from: usize, pos: usize) -> Found {
    if let Some(open) = substitution_at(text, pos) {
        let end = pos + open.len();
        return Some((text[from..end].to_owned(), end));
    }
    let (braced, name_end) = name_at(text, pos)?;
    let bytes = text.as_bytes();
    let (kept_end, default, end) = match braced {
        true => braced_end(text, name_end)?,
        false => (name_end, false, name_end),
    };
    if bytes
        .get(end)
        .is_some_and(|&b| is_unquoted_value_char(b) && b != BACKTICK_BYTE)
    {
        return None;
    }
    let shown = if default { MASKED } else { "" };
    let close = if braced { "}" } else { "" };
    Some((format!("{}{shown}{close}", &text[from..kept_end]), end))
}

/// Whether what `try_reference` kept opens a command whose output is the
/// value: the command is read on from there.
pub(super) fn opens_a_command(kept: &str) -> bool {
    kept.ends_with(COMMAND) || kept.ends_with(BACKTICK)
}

/// What opens a command's output at `pos`: `$(`, or a backtick that runs a
/// command.
fn substitution_at(text: &str, pos: usize) -> Option<&'static str> {
    let rest = &text[pos..];
    if rest.starts_with(COMMAND) {
        return Some(COMMAND);
    }
    (rest.starts_with(BACKTICK) && backtick_runs_a_command(text, pos)).then_some(BACKTICK)
}

/// Whether the backtick at `pos` opens a command: a program's name (lower
/// case letters, digits, `_`, `-`, `.` and `/`, as in `cat`, `gh`,
/// `./bin/key`) and a blank follow it. A secret in a code span has no such
/// name, or no blank before its closing backtick.
pub(super) fn backtick_runs_a_command(text: &str, pos: usize) -> bool {
    let start = pos + BACKTICK.len();
    let bytes = text.as_bytes();
    let named = bytes
        .get(start)
        .is_some_and(|&b| b.is_ascii_lowercase() || matches!(b, b'.' | b'/' | b'_'));
    let Some(end) = scan_capped(text, start, is_program_char) else {
        return false;
    };
    named && matches!(bytes.get(end), Some(b' ' | b'\t'))
}

fn is_program_char(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b'/')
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
    plain_reference_end(text, start) == Some(end) || substitution_at(text, start).is_some()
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
