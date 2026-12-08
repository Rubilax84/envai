//! A secret passed on a command line as the value of a long flag whose
//! name says secret (`--token x`, `--token=x`, `--password "x"`). A switch
//! that says secret only to one program (`docker login -p x`) is
//! in `switches`.

use super::key_value::{is_unquoted_value_char, names_secret};
use super::quote::{Quote, mask_quoted};
use super::{Found, MASKED, keep_masked, last_char, scan_name, scan_while, skip_blanks};

const LONG_FLAG: &str = "--";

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

/// The argument at `value_start` masked, quoted or not, after the text from
/// `i`; none when it is missing, empty or another flag.
pub(super) fn mask_argument(text: &str, i: usize, value_start: usize) -> Found {
    if Quote::at(text.as_bytes(), value_start).is_some() {
        return mask_quoted(text, i, value_start);
    }
    let kept = keep_masked(text, i, value_start);
    if kept.is_some() {
        return kept;
    }
    let value_end = scan_while(text, value_start, is_unquoted_value_char);
    let value = &text[value_start..value_end];
    if value.is_empty() || value.starts_with('-') {
        return None;
    }
    Some((format!("{}{MASKED}", &text[i..value_start]), value_end))
}

/// An argument starts the text or follows a blank or a quote.
pub(super) fn starts_argument(before: &str) -> bool {
    last_char(before).is_none_or(|c| c.is_ascii_whitespace() || matches!(c, '"' | '\''))
}
