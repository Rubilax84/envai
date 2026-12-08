//! Secrets in HTTP headers whose name does not say secret: the credentials
//! after an `Authorization` scheme (`Basic`, `Bearer`, `token`) and the
//! values of `Cookie` (every pair) and `Set-Cookie` (its first pair; the
//! attributes after it, `Path=/`, stay). Written as a header
//! (`Cookie: a=b`) or as a JSON key and value (`"Authorization": "Basic
//! x"`), escaped quotes included.

use super::quote::Quote;
use super::{Found, MASKED, is_word_boundary, masked_at, scan_capped, scan_while, skip_blanks};

const AUTHORIZATION: &str = "authorization";

/// The schemes whose credentials follow them; any other value stays, so
/// `Authorization: see the docs` is left alone.
const SCHEMES: &[&str] = &["basic", "bearer", "token"];

/// Each cookie header, and whether every pair it holds is a cookie.
const COOKIE_HEADERS: &[(&str, bool)] = &[("set-cookie", false), ("cookie", true)];

/// `Authorization: <scheme> <credentials>`, the credentials masked.
pub(super) fn try_authorization(text: &str, i: usize, before: &str) -> Found {
    let scheme_start = header_value(text, i, before, AUTHORIZATION)?;
    let scheme_end = scan_capped(text, scheme_start, |b| b.is_ascii_alphabetic())?;
    let scheme = &text[scheme_start..scheme_end];
    if !SCHEMES
        .iter()
        .any(|known| scheme.eq_ignore_ascii_case(known))
    {
        return None;
    }
    let start = skip_blanks(text.as_bytes(), scheme_end);
    let end = scan_while(text, start, is_credential_char);
    if start == scheme_end || end == start || masked_at(text, start) {
        return None;
    }
    Some((format!("{}{MASKED}", &text[i..start]), end))
}

/// `Cookie: a=1; b=2` and `Set-Cookie: a=1; Path=/`, the cookies' values
/// masked.
pub(super) fn try_cookie(text: &str, i: usize, before: &str) -> Found {
    let (start, every_pair) = COOKIE_HEADERS
        .iter()
        .find_map(|&(name, every)| Some((header_value(text, i, before, name)?, every)))?;
    let bytes = text.as_bytes();
    let mut out = String::from(&text[i..start]);
    let mut pos = start;
    while let Some(value_end) = mask_pair(text, pos, &mut out) {
        pos = value_end;
        if !every_pair || bytes.get(pos) != Some(&b';') {
            break;
        }
        let next = skip_blanks(bytes, pos + 1);
        out.push_str(&text[pos..next]);
        pos = next;
    }
    // A header whose values are masked already is passed over all the
    // same: declined, what its pairs hold would be read by the other
    // matchers on a second pass, and masked there.
    (pos > start).then_some((out, pos))
}

/// Writes the `name=value` pair at `pos` to `out`, its value masked, and
/// says where it ends; none, writing nothing, when no pair starts there or
/// its name runs past the cap.
fn mask_pair(text: &str, pos: usize, out: &mut String) -> Option<usize> {
    let name_end = scan_capped(text, pos, |b| {
        !matches!(b, b'=' | b';') && is_credential_char(b)
    })?;
    if name_end == pos || text.as_bytes().get(name_end) != Some(&b'=') {
        return None;
    }
    let value_start = name_end + 1;
    let value_end = scan_while(text, value_start, |b| b != b';' && is_credential_char(b));
    let value = &text[value_start..value_end];
    let hidden = !value.is_empty() && !masked_at(text, value_start);
    out.push_str(&text[pos..value_start]);
    out.push_str(if hidden { MASKED } else { value });
    Some(value_end)
}

/// Where the value of header `name` (lower case) starts, past its colon,
/// the blanks after it and the quote that opens a JSON value.
fn header_value(text: &str, i: usize, before: &str, name: &str) -> Option<usize> {
    if !is_word_boundary(before) {
        return None;
    }
    let bytes = text.as_bytes();
    let quote = Quote::at(bytes, i);
    let name_start = i + quote.map_or(0, Quote::len);
    let name_end = name_start + name.len();
    if !text.get(name_start..name_end)?.eq_ignore_ascii_case(name) {
        return None;
    }
    let mut pos = name_end;
    if let Some(q) = quote {
        if !q.closes_at(bytes, pos) {
            return None;
        }
        pos += q.len();
    }
    pos = skip_blanks(bytes, pos);
    if bytes.get(pos) != Some(&b':') || bytes.get(pos + 1) == Some(&b':') {
        return None;
    }
    pos = skip_blanks(bytes, pos + 1);
    Some(pos + Quote::at(bytes, pos).map_or(0, Quote::len))
}

/// A credential or a cookie ends at a blank, a line's end or a quote.
fn is_credential_char(b: u8) -> bool {
    !b.is_ascii_whitespace() && !matches!(b, b'"' | b'\'' | b'\\')
}
