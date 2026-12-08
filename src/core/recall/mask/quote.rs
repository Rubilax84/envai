//! A quote as written: `"` or `'`, or escaped inside a JSON-encoded string,
//! `\"`. Shared by every matcher that reads a quoted key or value.

use super::{Found, MASKED};

#[derive(Clone, Copy)]
pub(super) struct Quote {
    mark: u8,
    escaped: bool,
}

impl Quote {
    pub(super) fn at(bytes: &[u8], pos: usize) -> Option<Self> {
        match (bytes.get(pos), bytes.get(pos + 1)) {
            (Some(b'\\'), Some(&mark @ (b'"' | b'\''))) => Some(Self {
                mark,
                escaped: true,
            }),
            (Some(&mark @ (b'"' | b'\'')), _) => Some(Self {
                mark,
                escaped: false,
            }),
            _ => None,
        }
    }

    pub(super) fn len(self) -> usize {
        if self.escaped { 2 } else { 1 }
    }

    fn text(self) -> &'static str {
        match (self.escaped, self.mark) {
            (true, b'"') => "\\\"",
            (true, _) => "\\'",
            (false, b'"') => "\"",
            (false, _) => "'",
        }
    }

    pub(super) fn closes_at(self, bytes: &[u8], pos: usize) -> bool {
        Quote::at(bytes, pos).is_some_and(|q| q.mark == self.mark && q.escaped == self.escaped)
    }

    /// Where the value opened by this quote ends: at its closing quote, a
    /// line's end, or the text's end. A plain quote skips `\`-escapes.
    fn value_end(self, bytes: &[u8], mut pos: usize) -> usize {
        while pos < bytes.len() && bytes[pos] != b'\n' && bytes[pos] != b'\r' {
            if self.closes_at(bytes, pos) {
                break;
            }
            pos += if !self.escaped && bytes[pos] == b'\\' {
                2
            } else {
                1
            };
        }
        pos.min(bytes.len())
    }
}

/// The quoted value opening at `pos`, its quotes kept and what they hold
/// masked, written after `prefix`; none when no quote opens there, or the
/// value is empty or already masked.
pub(super) fn mask_quoted(text: &str, pos: usize, prefix: &str) -> Found {
    let bytes = text.as_bytes();
    let quote = Quote::at(bytes, pos)?;
    let start = pos + quote.len();
    let end = quote.value_end(bytes, start);
    if end == start || &text[start..end] == MASKED {
        return None;
    }
    let (close, next) = match quote.closes_at(bytes, end) {
        true => (quote.text(), end + quote.len()),
        false => ("", end),
    };
    Some((format!("{prefix}{}{MASKED}{close}", quote.text()), next))
}
