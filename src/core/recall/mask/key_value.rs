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
//! lexer.next();`), an unquoted value is masked only when it looks like a
//! secret, and a quoted one unless it reads as a sentence or is a
//! placeholder (`shape`). A key inside a quoted string (`getpass("Password:
//! ")`) has no value: the quote after it closes that string.
//!
//! A shell reference (`${DB_PASSWORD:-}`, `"$API_KEY"`) and a command's
//! output (`$(gh auth token)`) are kept (`reference`).

pub(super) use super::names::names_secret;
use super::quote::{Quote, keep_quoted, mask_quoted, quoted_content};
use super::shape::{is_kept, is_placeholder, looks_like_prose, looks_like_secret};
use super::value::{holds_mask, plain_end};
use super::{Found, MASKED, is_word_boundary, reference, scan_name, skip_blanks};

/// `type` before a name declares a TypeScript type (`type Token = ...`).
const TYPE_KEYWORD: &[u8] = b"type";

/// How many blanks may stand between `type` and the name: the bound keeps
/// the look back constant.
const TYPE_BLANKS_MAX: usize = 8;

pub(super) fn try_key_value(text: &str, i: usize, before: &str) -> Found {
    if !is_word_boundary(before) {
        return None;
    }
    let bytes = text.as_bytes();
    let quote = Quote::at(bytes, i);
    let name_start = i + quote.map_or(0, Quote::len);
    let name_end = scan_name(text, name_start)?;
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
    let (pos, spaced) = separator_end(bytes, pos)?;
    if declares_type(before) {
        return None;
    }
    match Quote::at(bytes, pos) {
        Some(value_quote) => {
            // A key inside a quoted string: the quote after it closes that
            // string (`getpass("Password: ")`), it opens no value.
            let closes_a_string = quote.is_none()
                && Quote::before(before.as_bytes()).is_some_and(|opened| opened.same(value_quote));
            (!closes_a_string).then(|| mask_quoted_value(text, i, pos, spaced))?
        }
        None => mask_plain_value(text, i, pos, spaced),
    }
}

/// The quoted value at `pos`: a reference or a command's output, kept as
/// `reference` keeps it; a placeholder, a literal, a path or a sentence,
/// kept whole; anything else masked.
fn mask_quoted_value(text: &str, i: usize, pos: usize, spaced: bool) -> Found {
    let bytes = text.as_bytes();
    let value_quote = Quote::at(bytes, pos)?;
    let content_start = pos + value_quote.len();
    if let Some((emit, end)) = reference::try_reference(text, i, content_start)
        && (value_quote.closes_at(bytes, end) || reference::opens_a_command(&emit))
    {
        return Some((emit, end));
    }
    let content = quoted_content(text, pos)?;
    let readable = is_placeholder(content) || is_kept(content);
    match readable || (spaced && looks_like_prose(content)) {
        true => keep_quoted(text, i, pos),
        false => mask_quoted(text, i, pos),
    }
}

/// The unquoted value at `pos`: a reference, a mask
/// already there, or a value masked unless code wrote it.
fn mask_plain_value(text: &str, i: usize, pos: usize, spaced: bool) -> Found {
    if let Some(found) = reference::try_reference(text, i, pos) {
        return Some(found);
    }
    let val_end = plain_end(text, pos, !spaced);
    let value = &text[pos..val_end];
    if holds_mask(value) {
        return Some((text[i..val_end].to_owned(), val_end));
    }
    if value.is_empty() || is_kept(value) || (spaced && !looks_like_secret(value)) {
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

/// Past `=`, `:`, `:=` or `=>`, and whether a blank stands on either side
/// of it; `==` and `::` are code, not an assignment, `=>` is an arrow
/// unless a quote follows it, and a line's end leaves nothing to mask.
fn separator_end(bytes: &[u8], name_end: usize) -> Option<(usize, bool)> {
    let mut pos = skip_blanks(bytes, name_end);
    let blank_before = pos > name_end;
    let sep = *bytes.get(pos)?;
    if sep != b'=' && sep != b':' {
        return None;
    }
    pos += 1;
    let mut arrow = false;
    match (sep, bytes.get(pos)) {
        (b':', Some(b'=')) => pos += 1,
        (b'=', Some(b'>')) => {
            pos += 1;
            arrow = true;
        }
        (_, Some(b'=' | b'>' | b':')) => return None,
        _ => {}
    }
    let value_start = skip_blanks(bytes, pos);
    let first = *bytes.get(value_start)?;
    let spaced = blank_before || value_start > pos;
    if arrow && Quote::at(bytes, value_start).is_none() {
        return None;
    }
    (first != b'\n' && first != b'\r').then_some((value_start, spaced))
}
