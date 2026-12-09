//! A secret passed on a command line: the value of a long flag whose name
//! says secret (`--token x`, `--token=x`, `--password "x"`), and the
//! password of a user flag (`curl -u admin:x`, `--user=admin:x`), a user
//! and group's numbers aside (`docker run -u 1000:1000`). An argument ends
//! at a blank, whatever it holds (`--password=Winter)2024`). A switch that
//! says secret only to one program (`docker login -p x`) is left to the
//! backstop (`entropy`).

use super::names::names_secret;
use super::quote::Quote;
use super::reference::stands_for_value;
use super::source::CLOSERS;
use super::value::holds_mask;
use super::{Found, MASKED, last_char, reference, scan_name, skip_blanks};

const LONG_FLAG: &str = "--";

/// A redirect: the value comes from a file, which is no secret.
const REDIRECT: u8 = b'<';

/// The flags that give a user and a password, `user:password`, and how the
/// argument follows them.
const USER_FLAGS: &[&str] = &["-u ", "-u\t", "--user ", "--user="];

/// `--<secret name> <value>` or `--<secret name>=<value>`.
pub(super) fn try_long_flag(text: &str, i: usize, before: &str) -> Found {
    if !starts_argument(before) || !text[i..].starts_with(LONG_FLAG) {
        return None;
    }
    let name_start = i + LONG_FLAG.len();
    let name_end = scan_name(text, name_start)?;
    if !names_secret(&text[name_start..name_end]) {
        return None;
    }
    let bytes = text.as_bytes();
    let value_start = match bytes.get(name_end) {
        Some(b'=') => name_end + 1,
        Some(b' ' | b'\t') => skip_blanks(bytes, name_end),
        _ => return None,
    };
    mask_argument(text, i, value_start)
}

/// `-u user:password`, `--user user:password`, `--user=user:password`, the
/// password masked.
pub(super) fn try_user_flag(text: &str, i: usize, before: &str) -> Found {
    let flag = USER_FLAGS
        .iter()
        .find(|flag| text[i..].starts_with(**flag))?;
    if !starts_argument(before) {
        return None;
    }
    let bytes = text.as_bytes();
    let start = skip_blanks(bytes, i + flag.len());
    let quote = Quote::value_at(text, start);
    let from = start + quote.map_or(0, Quote::len);
    let end = match quote {
        Some(q) => q.line_close(bytes, from, bytes.len())?,
        None => argument_end(bytes, from),
    };
    let colon = from + text[from..end].find(':')?;
    let (user, password) = (&text[from..colon], &text[colon + 1..end]);
    let numbers = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let kept = password.is_empty()
        || holds_mask(password)
        || stands_for_value(text, colon + 1, end)
        || (numbers(user) && numbers(password));
    (!kept).then(|| (format!("{}{MASKED}", &text[i..=colon]), end))
}

/// The argument at `value_start` masked, quoted or not, after the text from
/// `i`; none when it is missing, empty, another flag or a redirect; a
/// shell reference or a command's output is kept (`reference`).
fn mask_argument(text: &str, i: usize, value_start: usize) -> Found {
    let bytes = text.as_bytes();
    if let Some(quote) = Quote::value_at(text, value_start) {
        return quote.mask(text, i, value_start);
    }
    if let Some(kept) = reference::try_reference(text, i, value_start) {
        return Some(kept);
    }
    let value_end = argument_end(bytes, value_start);
    let value = &text[value_start..value_end];
    if holds_mask(value) {
        return Some((text[i..value_end].to_owned(), value_end));
    }
    if value.is_empty() || value.starts_with('-') || bytes[value_start] == REDIRECT {
        return None;
    }
    Some((format!("{}{MASKED}", &text[i..value_start]), value_end))
}

/// Where an unquoted argument ends: at a blank, before the marks that close
/// what it stands in (`"--password x"`, `--token x\"}`).
fn argument_end(bytes: &[u8], start: usize) -> usize {
    let blank = bytes[start..].iter().position(u8::is_ascii_whitespace);
    let mut end = blank.map_or(bytes.len(), |at| start + at);
    let masked = MASKED.as_bytes();
    while end > start
        && (CLOSERS.contains(&bytes[end - 1]) || bytes[end - 1] == b'\\')
        && !bytes[..end].ends_with(masked)
    {
        end -= 1;
    }
    end
}

/// An argument starts the text or follows a blank or a quote.
fn starts_argument(before: &str) -> bool {
    last_char(before).is_none_or(|c| c.is_ascii_whitespace() || matches!(c, '"' | '\''))
}
