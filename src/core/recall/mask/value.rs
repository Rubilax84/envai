//! What a value holds: whether it was masked before, and the characters
//! an unquoted value is made of.

use super::MASKED;

/// Whether the value has been masked already, in whole or in part: such a
/// value is passed over as it stands, so masking twice changes nothing.
pub(super) fn holds_mask(value: &str) -> bool {
    value.contains(MASKED)
}

pub(super) fn is_unquoted_value_char(b: u8) -> bool {
    !b.is_ascii_whitespace() && !matches!(b, b',' | b';' | b')' | b'}' | b']' | b'"' | b'\'')
}
