//! A quote as written: `"` or `'`, or escaped inside a JSON-encoded string,
//! `\"`; around a value, also markdown's code span (`` `x` ``). Shared by
//! every matcher that reads a quoted key or value.

use super::{Found, MASKED, reference};

const BACKTICK: u8 = b'`';

/// How far a quoted value left open at its line's end is looked for its
/// closing quote on later lines: the bound keeps every attempt constant.
const MAX_SPAN: usize = 512;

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

    /// The quote that opens a value at `pos`: one `at` reads, or a backtick
    /// that runs no command (`reference::backtick_runs_a_command`), the code
    /// span a reply writes a secret in (`` password: `Winter2026!x` ``).
    pub(super) fn value_at(text: &str, pos: usize) -> Option<Self> {
        let bytes = text.as_bytes();
        let code_span =
            bytes.get(pos) == Some(&BACKTICK) && !reference::backtick_runs_a_command(text, pos);
        Self::at(bytes, pos).or_else(|| {
            code_span.then_some(Self {
                mark: BACKTICK,
                escaped: false,
            })
        })
    }

    pub(super) fn len(self) -> usize {
        if self.escaped { 2 } else { 1 }
    }

    fn text(self) -> &'static str {
        match (self.escaped, self.mark) {
            (true, b'"') => "\\\"",
            (true, _) => "\\'",
            (false, b'"') => "\"",
            (false, BACKTICK) => "`",
            (false, _) => "'",
        }
    }

    /// The quote that ends `bytes`: `"`, `\"` or a backtick.
    pub(super) fn before(bytes: &[u8]) -> Option<Self> {
        let pos = bytes.len();
        let mark = *bytes.get(pos.checked_sub(1)?)?;
        let escaped = pos >= 2 && bytes[pos - 2] == b'\\';
        matches!(mark, b'"' | b'\'' | BACKTICK).then_some(Self { mark, escaped })
    }

    pub(super) fn closes_at(self, bytes: &[u8], pos: usize) -> bool {
        match self.escaped {
            true => bytes.get(pos) == Some(&b'\\') && bytes.get(pos + 1) == Some(&self.mark),
            false => bytes.get(pos) == Some(&self.mark),
        }
    }

    pub(super) fn same(self, other: Self) -> bool {
        self.mark == other.mark && self.escaped == other.escaped
    }

    /// Where the value opened by this quote ends: at its closing quote, or
    /// at the line's end or the text's when it does not close there. A
    /// plain quote skips `\`-escapes, and one left open at the line's end
    /// runs on to a quote that ends a later line within `MAX_SPAN`
    /// (`PASSWORD='two` / `lines'`).
    fn value_end(self, bytes: &[u8], start: usize) -> usize {
        let line_end = self.scan(bytes, start, false, bytes.len());
        if self.escaped || self.closes_at(bytes, line_end) || line_end >= bytes.len() {
            return line_end;
        }
        let limit = bytes.len().min(start + MAX_SPAN);
        let far = self.scan(bytes, line_end, true, limit);
        match far < limit && self.closes_at(bytes, far) {
            true => far,
            false => line_end,
        }
    }

    /// From `pos` to this quote closing, or to the line's end; `across`
    /// lines, to this quote closing at the end of a line, before `limit`.
    fn scan(self, bytes: &[u8], mut pos: usize, across: bool, limit: usize) -> usize {
        while pos < limit {
            let b = bytes[pos];
            if !across && (b == b'\n' || b == b'\r') {
                break;
            }
            if self.closes_at(bytes, pos) && (!across || ends_a_line(bytes, pos + self.len())) {
                break;
            }
            pos += if !self.escaped && b == b'\\' { 2 } else { 1 };
        }
        pos.min(limit)
    }

    /// What this quote, opening at `pos`, holds, up to its closing quote or
    /// the line's end.
    pub(super) fn content(self, text: &str, pos: usize) -> &str {
        let start = pos + self.len();
        &text[start..self.value_end(text.as_bytes(), start)]
    }

    /// The value this quote opens at `pos`, its quotes kept and what they
    /// hold masked, written after the text from `from`; none when the value
    /// is empty.
    pub(super) fn mask(self, text: &str, from: usize, pos: usize) -> Found {
        mask_rest(text, from, self, pos + self.len())
    }

    /// The value this quote opens at `pos`, its quotes and what they hold
    /// kept as written, after the text from `from`.
    pub(super) fn keep(self, text: &str, from: usize, pos: usize) -> Found {
        let bytes = text.as_bytes();
        let end = self.value_end(bytes, pos + self.len());
        let next = end
            + if self.closes_at(bytes, end) {
                self.len()
            } else {
                0
            };
        Some((text[from..next].to_owned(), next))
    }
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

/// Whether only blanks and what closes a value or a statement (`,`, `;`,
/// a bracket) stand from `pos` to the line's end.
fn ends_a_line(bytes: &[u8], pos: usize) -> bool {
    let from = pos.min(bytes.len());
    bytes[from..bytes.len().min(from + MAX_SPAN)]
        .iter()
        .find(|b| !matches!(b, b' ' | b'\t' | b',' | b';' | b')' | b'}' | b']'))
        .is_none_or(|&b| b == b'\n' || b == b'\r')
}
