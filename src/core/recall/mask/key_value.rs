//! A value whose key names a secret: `DB_PASSWORD=x`, `password = "x"`,
//! `"api_key": "x"`, `X-Api-Key: x`, `token := x`, and the same inside a
//! JSON-encoded string, where every quote is written `\"`.
//!
//! The key is judged by its last word. `password`, `secret`, `token` and
//! the like end a secret's name however it is joined (`dbpassword`,
//! `authToken`); `key`, `auth` and `pwd` only after `_`, `-` or a
//! capital (`api_key`, `X-Api-Key`, `apiKey`), since alone they are ordinary
//! (`key: value` in prose, the shell's `PWD`, `monkey`). A name that only
//! starts with one stays (`password_field`, `token_count = 3`): it names
//! something about the secret, not the secret.

use super::{Found, MASKED, is_token_char, is_word_boundary, scan_while};

/// End a secret's name however they are joined to what comes before.
const SECRET_WORDS: &[&str] = &[
    "password",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "credential",
    "credentials",
    "apikey",
    "accesskey",
    "privatekey",
];

/// End a secret's name only as a word of their own.
const COMPOUND_WORDS: &[&str] = &["key", "auth", "pwd"];

/// A quote as written: `"` or `'`, or escaped inside a JSON string, `\"`.
#[derive(Clone, Copy)]
struct Quote {
    mark: u8,
    escaped: bool,
}

impl Quote {
    fn at(bytes: &[u8], pos: usize) -> Option<Self> {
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

    fn len(self) -> usize {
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

    fn closes_at(self, bytes: &[u8], pos: usize) -> bool {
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

pub(super) fn try_key_value(text: &str, i: usize, prev: Option<char>) -> Found {
    if !is_word_boundary(prev) {
        return None;
    }
    let bytes = text.as_bytes();
    let quote = Quote::at(bytes, i);
    let name_start = i + quote.map_or(0, Quote::len);
    let name_end = scan_while(text, name_start, is_token_char);
    if !names_secret(&text[name_start..name_end]) {
        return None;
    }
    let mut pos = name_end;
    if let Some(q) = quote {
        if !q.closes_at(bytes, pos) {
            return None;
        }
        pos += q.len();
    }
    pos = separator_end(bytes, pos)?;
    let prefix = &text[i..pos];
    if let Some(q) = Quote::at(bytes, pos) {
        let val_start = pos + q.len();
        let val_end = q.value_end(bytes, val_start);
        if val_end == val_start || &text[val_start..val_end] == MASKED {
            return None;
        }
        let closed = q.closes_at(bytes, val_end);
        let (close, next) = match closed {
            true => (q.text(), val_end + q.len()),
            false => ("", val_end),
        };
        return Some((format!("{prefix}{}{MASKED}{close}", q.text()), next));
    }
    let val_end = scan_while(text, pos, is_unquoted_value_char);
    if val_end == pos || &text[pos..val_end] == MASKED {
        return None;
    }
    Some((format!("{prefix}{MASKED}"), val_end))
}

/// Past `=`, `:` or `:=` with blanks around it; `==`, `=>` and `::` are
/// code, not an assignment, and a line's end leaves nothing to mask.
fn separator_end(bytes: &[u8], pos: usize) -> Option<usize> {
    let blank = |b: &u8| *b == b' ' || *b == b'\t';
    let mut pos = pos + bytes[pos..].iter().take_while(|b| blank(b)).count();
    let sep = *bytes.get(pos)?;
    if sep != b'=' && sep != b':' {
        return None;
    }
    pos += 1;
    match (sep, bytes.get(pos)) {
        (b':', Some(b'=')) => pos += 1,
        (_, Some(b'=' | b'>' | b':')) => return None,
        _ => {}
    }
    pos += bytes[pos..].iter().take_while(|b| blank(b)).count();
    let first = *bytes.get(pos)?;
    (first != b'\n' && first != b'\r').then_some(pos)
}

/// Whether a key's last word says its value is a secret.
fn names_secret(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    if SECRET_WORDS.iter().any(|word| lower.ends_with(word)) {
        return true;
    }
    COMPOUND_WORDS.iter().any(|word| {
        let Some(at) = lower.len().checked_sub(word.len()).filter(|&at| at > 0) else {
            return false;
        };
        let bytes = name.as_bytes();
        let joined = matches!(bytes[at - 1], b'_' | b'-');
        let hump = bytes[at].is_ascii_uppercase() && !bytes[at - 1].is_ascii_uppercase();
        lower.ends_with(word) && (joined || hump)
    })
}

fn is_unquoted_value_char(b: u8) -> bool {
    !b.is_ascii_whitespace() && !matches!(b, b',' | b';' | b')' | b'}' | b']' | b'"' | b'\'')
}
