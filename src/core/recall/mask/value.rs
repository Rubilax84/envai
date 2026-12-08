//! Where an unquoted value ends, read the same way by every matcher that
//! masks one: at a blank, a quote (an escaped one too) or a closing bracket
//! that closes none the value opened (`Pass(word)2024` is one value), with
//! a mask already written inside it read as one piece. What it holds says
//! whether it was masked before.
//!
//! A value written `KEY=value` runs on through a `;` or a `,` that a word
//! follows (`DB_PASSWORD=abc;def123` is one password), unless the word is
//! the next key of a list (`Pwd=x;Database=app`, `a=1,b=2`): only the
//! next name is read, bounded by `MAX_NAME_LEN`, so the scan stays linear.

use super::{MASKED, masked_at, scan_name};

/// How far an unquoted value goes from `start`. `joined` lets it run on
/// through `;` and `,` (see the module's text).
pub(super) fn plain_end(text: &str, start: usize, joined: bool) -> usize {
    let bytes = text.as_bytes();
    let mut pos = start;
    let mut opened = 0usize;
    while pos < bytes.len() {
        if masked_at(text, pos) {
            pos += MASKED.len();
            continue;
        }
        let b = bytes[pos];
        if joined && matches!(b, b';' | b',') && continues_after(text, pos + 1) {
            pos += 1;
            continue;
        }
        if matches!(b, b')' | b']' | b'}') && opened > 0 {
            opened -= 1;
            pos += 1;
            continue;
        }
        if !is_unquoted_value_char(b) || escapes_a_quote(bytes, pos) {
            break;
        }
        opened += usize::from(matches!(b, b'(' | b'[' | b'{'));
        pos += 1;
    }
    pos
}

/// `\"` or `\'`: the quote of a JSON-encoded string closing around the
/// value, which is no part of it.
fn escapes_a_quote(bytes: &[u8], pos: usize) -> bool {
    bytes[pos] == b'\\' && matches!(bytes.get(pos + 1), Some(b'"' | b'\''))
}

/// Whether the value has been masked already, in whole or in part: such a
/// value is passed over as it stands, so masking twice changes nothing.
pub(super) fn holds_mask(value: &str) -> bool {
    value.contains(MASKED)
}

/// After a `;` or `,`: more of the same value, not the next `name=` pair.
fn continues_after(text: &str, pos: usize) -> bool {
    let bytes = text.as_bytes();
    if !bytes.get(pos).is_some_and(|&b| is_unquoted_value_char(b)) {
        return false;
    }
    !scan_name(text, pos).is_some_and(|end| end > pos && bytes.get(end) == Some(&b'='))
}

pub(super) fn is_unquoted_value_char(b: u8) -> bool {
    !b.is_ascii_whitespace() && !matches!(b, b',' | b';' | b')' | b'}' | b']' | b'"' | b'\'')
}
