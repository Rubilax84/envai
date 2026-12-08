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

    /// The quote that ends `bytes`: `"` or `\"`.
    pub(super) fn before(bytes: &[u8]) -> Option<Self> {
        let pos = bytes.len();
        let mark = *bytes.get(pos.checked_sub(1)?)?;
        let escaped = pos >= 2 && bytes[pos - 2] == b'\\';
        matches!(mark, b'"' | b'\'').then_some(Self { mark, escaped })
    }

    pub(super) fn closes_at(self, bytes: &[u8], pos: usize) -> bool {
        Quote::at(bytes, pos).is_some_and(|q| self.same(q))
    }

    pub(super) fn same(self, other: Self) -> bool {
        self.mark == other.mark && self.escaped == other.escaped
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

/// What the quote opening at `pos` holds, up to its closing quote or the
/// line's end.
pub(super) fn quoted_content(text: &str, pos: usize) -> Option<&str> {
    let quote = Quote::at(text.as_bytes(), pos)?;
    let start = pos + quote.len();
    Some(&text[start..quote.value_end(text.as_bytes(), start)])
}

/// The quoted value opening at `pos`, its quotes kept and what they hold
/// masked, written after the text from `from`; none when no quote opens
/// there or the value is empty.
pub(super) fn mask_quoted(text: &str, from: usize, pos: usize) -> Found {
    let quote = Quote::at(text.as_bytes(), pos)?;
    mask_rest(text, from, quote, pos + quote.len())
}

/// The quoted value opening at `pos`, its quotes and what they hold kept
/// as written, after the text from `from`.
pub(super) fn keep_quoted(text: &str, from: usize, pos: usize) -> Found {
    let bytes = text.as_bytes();
    let quote = Quote::at(bytes, pos)?;
    let end = quote.value_end(bytes, pos + quote.len());
    let next = end
        + if quote.closes_at(bytes, end) {
            quote.len()
        } else {
            0
        };
    Some((text[from..next].to_owned(), next))
}

/// What `quote` holds from `start`, inside it, masked to its closing quote,
/// written after the text from `from` (which the opening quote is part
/// of). One already masked comes out the same and is passed over the same
/// way, so masking twice changes nothing.
fn mask_rest(text: &str, from: usize, quote: Quote, start: usize) -> Found {
    let bytes = text.as_bytes();
    let end = quote.value_end(bytes, start);
    if end == start {
        return None;
    }
    let (close, next) = match quote.closes_at(bytes, end) {
        true => (quote.text(), end + quote.len()),
        false => ("", end),
    };
    Some((format!("{}{MASKED}{close}", &text[from..start]), next))
}
