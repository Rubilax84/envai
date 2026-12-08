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
//!   (`accessToken`, `None`, `undefined`), so it stays. That keeps a
//!   passphrase of letters alone too (`password = correcthorsebatterystaple`):
//!   unquoted with blanks it cannot be told from a name, and is left.
//!
//! A quoted value with blanks around its separator is masked unless it
//! reads as a sentence (`looks_like_prose`), the text a translation file or
//! a form holds under a secret's name (`"forgotPassword": "Forgot
//! password?"`, `password: 'Password is required'`): two words or more,
//! the first capitalised, letters only (an apostrophe or a hyphen inside a
//! word, punctuation after it), no digit. A password is seldom that
//! (`"hunter2xyz"`, `"Tr0ub4dor&3"` and `"correct horse battery staple"` are
//! masked). A single word is not judged a sentence (`"password":
//! "Password"` is masked): one word is what a password is, and a label lost
//! costs less than a password shown.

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

/// Whether a quoted value reads as a sentence rather than a password (see
/// the module's text).
pub(super) fn looks_like_prose(value: &str) -> bool {
    value.contains(' ')
        && value.chars().next().is_some_and(char::is_uppercase)
        && value.split(' ').all(is_prose_word)
}

/// Letters, an apostrophe or a hyphen inside, punctuation after.
fn is_prose_word(word: &str) -> bool {
    let word = word.trim_end_matches(PROSE_PUNCTUATION);
    word.chars().next().is_some_and(char::is_alphabetic)
        && word
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '\'' | '\u{2019}' | '-'))
}

const PROSE_PUNCTUATION: &[char] = &[',', '.', '?', '!', ':', ';', '\u{2026}'];
