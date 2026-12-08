//! A value whose key names a secret (`names`): `DB_PASSWORD=x`, `password
//! = "x"`, `"api_key": "x"`, `X-Api-Key: x`, `token := x`, `'password' =>
//! 'x'`, `os.environ["API_KEY"] = "x"`, and the same inside a JSON-encoded
//! string, where every quote is written `\"`. A TypeScript `type Token =
//! ...` declares a type, and `=>` is an arrow unless a quoted value
//! follows it.
//!
//! Written `KEY=value`, the environment's way, any value is masked but one
//! that is never a secret (`shape::is_kept`). With a blank on either side
//! of the separator, the way code assigns and types (`let token =
//! lexer.next();`) and prose tells (`the password is x`), an unquoted
//! value is masked too unless it only says where the secret comes from
//! (`source`), and a quoted one unless it reads as a sentence or is a
//! placeholder (`shape`). A key inside a quoted string (`getpass("Password:
//! ")`) has no value: the quote after it closes that string.
//!
//! A shell reference (`${DB_PASSWORD:-}`, `"$API_KEY"`) and a command's
//! output (`$(gh auth token)`) are kept (`reference`); a code span is a
//! quoted value (`` password: `x` ``). What joins a key to its value, in
//! code, prose and tables, is read by `separator`.

pub(super) use super::names::names_secret;
use super::quote::Quote;
use super::separator::{opens_a_cell, separator_end};
use super::shape::{is_kept, is_placeholder, looks_like_prose};
use super::source::names_a_source;
use super::value::{holds_mask, plain_end};
use super::{Found, MASKED, is_token_char, is_word_boundary, last_char, reference, scan_capped};

/// The first byte of every full-width form, its colon `：` among them.
const FULL_WIDTH_LEAD: u8 = 0xEF;

/// `type` before a name declares a TypeScript type (`type Token = ...`).
const TYPE_KEYWORD: &[u8] = b"type";

/// How many blanks may stand between `type` and the name: the bound keeps
/// the look back constant.
const TYPE_BLANKS_MAX: usize = 8;

pub(super) fn try_key_value(text: &str, i: usize, before: &str) -> Found {
    let bytes = text.as_bytes();
    if !is_word_boundary(before) || inside_a_word(bytes[i], before) {
        return None;
    }
    let quote = Quote::at(bytes, i);
    let name_start = i + quote.map_or(0, Quote::len);
    let name_end = scan_key_name(text, name_start)?;
    if !names_secret(&text[name_start..name_end]) {
        return None;
    }
    let mut pos = name_end;
    if let Some(q) = quote {
        if !q.closes_at(bytes, pos) {
            return None;
        }
        pos += q.len();
        // A subscript: `os.environ["API_KEY"] = ...`.
        if before.ends_with('[') && bytes.get(pos) == Some(&b']') {
            pos += 1;
        }
    }
    let (pos, spaced) = separator_end(bytes, pos, opens_a_cell(before))?;
    if declares_type(before) {
        return None;
    }
    match Quote::value_at(text, pos) {
        Some(value_quote) => {
            // A key inside a quoted string: the quote after it closes that
            // string (`getpass("Password: ")`), it opens no value.
            let closes_a_string = quote.is_none()
                && Quote::before(before.as_bytes()).is_some_and(|opened| opened.same(value_quote));
            (!closes_a_string).then(|| mask_quoted_value(text, i, pos, value_quote, spaced))?
        }
        None => mask_plain_value(text, i, pos, spaced),
    }
}

/// A letter of another alphabet right after one: the middle of a word,
/// where no key starts (`is_word_boundary` reads only ASCII).
fn inside_a_word(first: u8, before: &str) -> bool {
    !first.is_ascii() && last_char(before).is_some_and(char::is_alphanumeric)
}

/// The end of a key's name from `pos`: token characters and letters of
/// other alphabets (`пароль`), bounded as every name is. The lead byte of
/// the full-width forms ends it: `password：x` is a key and its value.
fn scan_key_name(text: &str, pos: usize) -> Option<usize> {
    scan_capped(text, pos, |b| {
        is_token_char(b) || (!b.is_ascii() && b != FULL_WIDTH_LEAD)
    })
}

/// The quoted value at `pos`: a reference or a command's output, kept as
/// `reference` keeps it; a placeholder, a literal, a path or a sentence,
/// kept whole; anything else masked.
fn mask_quoted_value(text: &str, i: usize, pos: usize, value_quote: Quote, spaced: bool) -> Found {
    let bytes = text.as_bytes();
    let content_start = pos + value_quote.len();
    if let Some((emit, end)) = reference::try_reference(text, i, content_start)
        && (value_quote.closes_at(bytes, end) || reference::opens_a_command(&emit))
    {
        return Some((emit, end));
    }
    let content = value_quote.content(text, pos);
    // What runs on to another line is read whole, never kept unread.
    let one_line = !content.contains(['\n', '\r']);
    let readable = one_line && (is_placeholder(content) || is_kept(content));
    match readable || (one_line && spaced && looks_like_prose(content)) {
        true => value_quote.keep(text, i, pos),
        false => value_quote.mask(text, i, pos),
    }
}

/// The unquoted value at `pos`: a reference, a mask already there, or a
/// value masked unless it is never a secret or, spaced, names its source.
fn mask_plain_value(text: &str, i: usize, pos: usize, spaced: bool) -> Found {
    if let Some(found) = reference::try_reference(text, i, pos) {
        return Some(found);
    }
    let val_end = plain_end(text, pos, !spaced);
    let value = &text[pos..val_end];
    if holds_mask(value) {
        return Some((text[i..val_end].to_owned(), val_end));
    }
    if value.is_empty() || is_kept(value) || (spaced && names_a_source(text, pos, value)) {
        return None;
    }
    Some((format!("{}{MASKED}", &text[i..pos]), val_end))
}

/// Whether `type` and blanks end what was written before the name.
fn declares_type(before: &str) -> bool {
    let bytes = before.as_bytes();
    let i = bytes.len();
    let from = i.saturating_sub(TYPE_KEYWORD.len() + TYPE_BLANKS_MAX);
    let window = &bytes[from..i];
    let Some(word_end) = window.iter().rposition(|&b| b != b' ' && b != b'\t') else {
        return false;
    };
    let word_end = from + word_end + 1;
    let Some(word_start) = word_end.checked_sub(TYPE_KEYWORD.len()) else {
        return false;
    };
    &bytes[word_start..word_end] == TYPE_KEYWORD && is_word_boundary(&before[..word_start])
}
