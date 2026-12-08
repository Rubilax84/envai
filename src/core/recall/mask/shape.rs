//! Whether an unquoted value written with blanks around its separator
//! (`api_key = x`, `PASSWORD: x`) looks like a secret rather than code.
//! `let token = lexer.next();`, `self.password = None` and
//! `token: string` assign or type a name; a secret there is a token:
//!
//! - at least `MIN_LEN` characters, every one of `A-Z a-z 0-9 _ - + / = . ~`
//!   (so a call, an index, a type or a reference, with `(`, `[`, `<` or
//!   `&`, is never one);
//! - not a dotted path of identifiers (`process.env.API_KEY`, `lexer.next`);
//! - a digit, or one of `- + / = ~` that no identifier holds. A word of
//!   letters alone, mixed case or not, is how code names a variable
//!   (`accessToken`, `None`, `undefined`), so it stays.

/// Shorter values are left: `hunter2` is a weak password and `token1` a
/// variable, and only a length tells them apart from a key.
const MIN_LEN: usize = 8;

pub(super) fn looks_like_secret(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= MIN_LEN
        && bytes.iter().all(|&b| is_token_value_char(b))
        && !is_identifier_path(value)
        && bytes
            .iter()
            .any(|&b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'/' | b'=' | b'~'))
}

fn is_token_value_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+' | b'/' | b'=' | b'.' | b'~')
}

/// `a.b.c` where every part is an identifier: at least one dot, since a
/// single word is judged by its digits.
fn is_identifier_path(value: &str) -> bool {
    value.contains('.') && value.split('.').all(is_identifier)
}

fn is_identifier(part: &str) -> bool {
    let mut bytes = part.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
