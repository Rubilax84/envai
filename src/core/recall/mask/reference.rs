//! A shell parameter reference where a value would stand: `$NAME`,
//! `${NAME}`, `${NAME:-default}`. It says where the value comes from, not
//! what it is, so it is kept; only a default written into it is masked
//! (`${DB_PASSWORD:-[masked]}`). A reference followed by more of the value
//! (`$HOME/x`, `${A}b`) is not one: the value is judged whole.

use super::key_value::is_unquoted_value_char;
use super::{Found, MASKED, scan_capped};

const OPEN: &str = "${";
const CLOSE: u8 = b'}';

/// What may stand between a name and its default: `${NAME:-default}`.
const OPERATORS: &[&str] = &[":-", ":=", ":?", ":+", "-", "=", "?", "+"];

/// The reference at `pos`, written after the text from `from`.
pub(super) fn try_reference(text: &str, from: usize, pos: usize) -> Found {
    let bytes = text.as_bytes();
    if bytes.get(pos) != Some(&b'$') {
        return None;
    }
    let braced = text[pos..].starts_with(OPEN);
    let name_start = pos + if braced { OPEN.len() } else { 1 };
    let name_end = scan_capped(text, name_start, |b| b.is_ascii_alphanumeric() || b == b'_')?;
    if name_end == name_start || bytes[name_start].is_ascii_digit() {
        return None;
    }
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
