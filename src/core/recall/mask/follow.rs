//! What stands between a secret's name and the rest of its line (`line`):
//! the marks around a label (`**Password:**`, `_Password_:`, `` `password`:
//! ``, `[password]:`, `<Password>`, `"api_key":`), a separator (`=`, `:`,
//! `：`, `:=`, `=>`, a table's `|`, a comparison, `||`, `??`) or a word of
//! prose (`is`, `was`, `are`), and blanks; after a quoted name, a line
//! break before its separator (`{"password"` then `: "x"}`) and a block's
//! value member (`variable "db_password" { default = "x" }`). None of them is needed: what
//! comes after the name is the value whatever stands there. The rest is
//! where the value starts, and whether a label's colon or `=` said so.
//!
//! A name used in code is no label, and has no value after it: called,
//! indexed or read further (`password(`, `token[0]`, `password.length`,
//! `auth::Token`, `token?.x`, `self->token`, `Token<T>`,
//! `password/reset`), or a table's header (`| password | user |` above
//! its delimiter row).

use super::quote::Quote;
use super::skip_blanks;
use super::table::delimiter_follows;

/// How far the marks and separators after a name are read: the bound keeps
/// every attempt constant.
const MAX_SEPARATOR: usize = 32;

/// Separators, longest first; the first ones a label's.
const LABELS: &[&str] = &[":=", "：", "=>", "=", ":"];
const OTHERS: &[&str] = &["===", "!==", "==", "!=", "||", "??", "&&", "|"];

/// Words that join a name to its value in prose: `the password is x`.
const PROSE: &[&str] = &["is", "was", "are"];

/// HTTP schemes kept before the credentials they introduce.
const SCHEMES: &[&str] = &["basic", "bearer", "token"];

/// Emphasis around a label: `**Password:**`, `_Password_`, `~~x~~`.
const EMPHASIS: &[u8] = b"*_~";

/// The members of a block that hold a quoted name's value: Terraform's
/// `variable "db_password" { default = "x" }`.
const BLOCK_VALUES: &[&str] = &["default", "value"];

/// After a name, glued to it, what reads it further as code.
const READ_ON: &[&[u8]] = &[b"::", b"?.", b"->"];

/// What follows a secret's name.
pub(super) struct Follow {
    /// Where the value is judged from: its opening quote, if any.
    pub(super) value: usize,
    /// Where the value starts: past the quote that opens it and an HTTP
    /// scheme.
    pub(super) start: usize,
    /// The quote that opens the value, just before `start`.
    pub(super) opened: Option<Quote>,
    /// A colon, `=` or `:=` stood between: a label's.
    pub(super) labelled: bool,
    /// The colon was a colon: what ends its line is on the next.
    pub(super) colon: bool,
    /// The quote the name stands in, never closed after it: the name is
    /// inside a string (`getpass("Password: ")`).
    pub(super) inside: Option<Quote>,
    /// The name is an XML tag's: the value ends where a tag closes.
    pub(super) tag: bool,
    /// The name stood whole in quotes (`"password"`, `` `token` ``).
    pub(super) quoted: bool,
}

/// What follows the name that ends at `end`; `key_quote` is the quote just
/// before the name. None when the name is used in code.
pub(super) fn follow(
    text: &str,
    end: usize,
    before: &str,
    key_quote: Option<Quote>,
) -> Option<Follow> {
    let bytes = text.as_bytes();
    if reads_on(bytes, end) {
        return None;
    }
    let tag = before.ends_with('<') && bytes.get(end) == Some(&b'>');
    let mut pos = end + usize::from(tag);
    let mut inside = key_quote;
    let (mut labelled, mut colon, mut joined, mut quoted) = (false, false, false, false);
    while pos < bytes.len() && pos < end + MAX_SEPARATOR {
        let b = bytes[pos];
        let glued = pos > 0 && !matches!(bytes[pos - 1], b' ' | b'\t');
        if b == b' ' || b == b'\t' {
            pos += 1;
        } else if let Some(len) = line_break(bytes, pos).filter(|_| quoted && !joined) {
            // A quoted name's separator may start the next line.
            pos += len;
        } else if let Some(len) = block_value(bytes, pos).filter(|_| quoted && !joined) {
            pos += len;
        } else if let Some(q) = inside.filter(|q| glued && !joined && q.closes_at(bytes, pos)) {
            pos += q.len();
            inside = None;
            quoted = true;
        } else if (glued && !joined && matches!(b, b')' | b']' | b'}' | b'?' | b'!'))
            || (EMPHASIS.contains(&b) && (!joined || closes_emphasis(bytes, pos)))
        {
            // What closes the label, or emphasises it.
            pos += 1;
        } else if let Some(label) = LABELS
            .iter()
            .find(|s| bytes[pos..].starts_with(s.as_bytes()))
        {
            colon |= label.ends_with(':') || *label == "：";
            labelled = true;
            joined = true;
            pos += label.len();
        } else if let Some(other) = OTHERS
            .iter()
            .find(|s| bytes[pos..].starts_with(s.as_bytes()))
        {
            if *other == "|" && delimiter_follows(bytes, pos) {
                return None;
            }
            joined = true;
            pos += other.len();
        } else if let Some(len) = scheme_at(bytes, pos).filter(|_| joined && !glued) {
            pos += len;
        } else if let Some(len) = prose_at(bytes, pos).filter(|_| !joined && !glued) {
            joined = true;
            pos += len;
        } else {
            break;
        }
    }
    let opened = Quote::value_at(text, pos).filter(|q| inside.is_none_or(|i| !i.same(*q)));
    let mut start = pos + opened.map_or(0, Quote::len);
    if let Some(len) = scheme_at(bytes, start).filter(|_| joined && opened.is_some()) {
        start = skip_blanks(bytes, start + len);
    }
    Some(Follow {
        value: pos,
        start,
        opened,
        labelled,
        colon,
        inside,
        tag,
        quoted,
    })
}

/// Whether the name ending at `end` is called, indexed or read further.
fn reads_on(bytes: &[u8], end: usize) -> bool {
    let next = bytes.get(end + 1).copied();
    let word = |b: Option<u8>| b.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
    match bytes.get(end) {
        Some(b'(' | b'[') => true,
        Some(b'.') => word(next),
        Some(b'<') => next.is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'&' | b'\'')),
        Some(b'/') => next.is_some_and(|b| !b.is_ascii_whitespace()),
        _ => READ_ON.iter().any(|joint| bytes[end..].starts_with(joint)),
    }
}

/// The length of the line break at `pos`, if one is there.
fn line_break(bytes: &[u8], pos: usize) -> Option<usize> {
    match bytes.get(pos..) {
        Some([b'\n', ..]) => Some(1),
        Some([b'\r', b'\n', ..]) => Some(2),
        _ => None,
    }
}

/// Past a block's opening brace and the member that holds its value
/// (`{ default`, `{` then `value` on the next line); its `=` is a label's,
/// and a longer word (`defaults`) stops the separators there.
fn block_value(bytes: &[u8], pos: usize) -> Option<usize> {
    if bytes.get(pos) != Some(&b'{') {
        return None;
    }
    let mut at = skip_blanks(bytes, pos + 1);
    at = skip_blanks(bytes, at + line_break(bytes, at).unwrap_or(0));
    word_len(bytes, at, BLOCK_VALUES).map(|len| at + len - pos)
}

/// Whether the emphasis at `pos` closes a label (`**Password:** x`): a
/// blank or the line's end comes after it, not a value (`password: *x`).
fn closes_emphasis(bytes: &[u8], pos: usize) -> bool {
    let run = bytes[pos..]
        .iter()
        .take_while(|b| EMPHASIS.contains(b))
        .count();
    bytes.get(pos + run).is_none_or(u8::is_ascii_whitespace)
}

/// Past a word of prose that joins a name to its value, and a colon after it.
fn prose_at(bytes: &[u8], pos: usize) -> Option<usize> {
    let len = word_len(bytes, pos, PROSE)?;
    let colon = usize::from(bytes.get(pos + len) == Some(&b':'));
    let after = bytes.get(pos + len + colon);
    after
        .is_none_or(|b| b.is_ascii_whitespace())
        .then_some(len + colon)
}

/// Past an HTTP scheme and the blank after it: `Bearer x` keeps `Bearer`.
fn scheme_at(bytes: &[u8], pos: usize) -> Option<usize> {
    let len = word_len(bytes, pos, SCHEMES)?;
    matches!(bytes.get(pos + len), Some(b' ' | b'\t')).then_some(len)
}

/// The length of the one of `words` written at `pos`, in any case.
fn word_len(bytes: &[u8], pos: usize, words: &[&str]) -> Option<usize> {
    words.iter().map(|word| word.as_bytes()).find_map(|word| {
        let said = bytes.get(pos..pos + word.len())?;
        said.eq_ignore_ascii_case(word).then_some(word.len())
    })
}
