//! A secret's name with nothing after it on its line (`line`) has its
//! value on the next line that is not blank, when the name is a label (a
//! colon after it: `Password:`, `secret: |`) or stands alone on its line
//! (`### Password`, `**API key**`): that line is masked, whatever it holds,
//! past its indentation and the mark of a list item (`- x`, `1. x`), one
//! line only. Kept are code (`if password:`), a line that only says where
//! the secret comes from (`source`) and a YAML key below (`user: bob`).

use super::Found;
use super::line::{line_end, masked_to, near_line_end};
use super::source::{Rest, judge};

/// How far blank lines are passed over to the next: a constant.
const MAX_GAP: usize = 64;

/// How much of the line before the name is looked at: a constant.
const MAX_LINE_START: usize = 64;

/// What alone may stand before a name on its line: a heading's, a list's
/// or emphasis's marks, a number.
const MARKUP: &[u8] = b" \t#*_->+`[(0123456789.";

/// Lines of code whose colon opens a block, not a value.
const BLOCKS: &[&str] = &[
    "if", "elif", "else", "while", "for", "def", "class", "with", "return", "match", "case", "try",
    "except",
];

/// The marks of a list item, or of a quote.
const ITEMS: &[&[u8]] = &[b"- ", b"* ", b"+ ", b"> "];

/// The line after the one the name at `i` ends, its value masked.
pub(super) fn try_next_line(
    text: &str,
    i: usize,
    end: usize,
    name: &str,
    before: &str,
    colon: bool,
) -> Found {
    let start = line_start(before)?;
    if !(colon || start.bytes().all(|b| MARKUP.contains(&b))) || opens_a_block(start) {
        return None;
    }
    let value = value_start(text.as_bytes(), end)?;
    if is_yaml_key(text.as_bytes(), value) {
        return None;
    }
    let value_end = near_line_end(text, value).unwrap_or_else(|| line_end(text, value));
    (judge(text, value, value_end, name) == Rest::Value)
        .then(|| masked_to(text, i, value, value_end))
}

/// What the name's line holds before it; none when that is longer than is
/// looked at.
fn line_start(before: &str) -> Option<&str> {
    let bytes = before.as_bytes();
    let from = bytes.len().saturating_sub(MAX_LINE_START);
    match bytes[from..].iter().rposition(|&b| b == b'\n') {
        Some(at) => Some(&before[from + at + 1..]),
        None => (from == 0).then_some(before),
    }
}

/// Whether the line opens a block of code: its first word is one of
/// `BLOCKS`.
fn opens_a_block(start: &str) -> bool {
    let first = start
        .trim_start()
        .split(|c: char| !c.is_ascii_alphabetic())
        .next();
    first.is_some_and(|word| BLOCKS.contains(&word))
}

/// Where the value starts on the next line that is not blank: past its
/// indentation and a list item's mark.
fn value_start(bytes: &[u8], end: usize) -> Option<usize> {
    let mut pos = end;
    while pos < bytes.len() && pos < end + MAX_GAP && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    if pos >= bytes.len() || bytes[pos].is_ascii_whitespace() {
        return None;
    }
    if let Some(item) = ITEMS.iter().find(|item| bytes[pos..].starts_with(item)) {
        pos += item.len();
    } else {
        let digits = bytes[pos..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits > 0 && bytes[pos + digits..].starts_with(b". ") {
            pos += digits + 2;
        }
    }
    (pos < bytes.len() && !matches!(bytes[pos], b'\n' | b'\r')).then_some(pos)
}

/// `name:` and a blank or the line's end: a key of the mapping the name
/// opens.
fn is_yaml_key(bytes: &[u8], pos: usize) -> bool {
    let name = bytes[pos..]
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        .count();
    name > 0
        && bytes.get(pos + name) == Some(&b':')
        && bytes
            .get(pos + name + 1)
            .is_none_or(|b| b.is_ascii_whitespace())
}
