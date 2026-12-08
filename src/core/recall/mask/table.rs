//! A markdown table whose header names a secret: `| user | password |`,
//! the delimiter row, then rows whose cell under that header is the
//! secret, masked as an unquoted value written with blanks is (`source`):
//! `| bob | [masked] |`. A row with its key in a cell of its own
//! (`| password | x |`) is `key_value`'s; a header row holds names, never
//! a value (`delimiter_follows`).

use super::key_value::names_secret;
use super::shape::is_kept;
use super::source::names_a_source;
use super::value::holds_mask;
use super::{MASKED, skip_blanks};

const CELL: char = '|';

/// How far a row is looked through for its end: the bound keeps the look
/// ahead from a header cell constant.
const MAX_ROW: usize = 512;

/// `text` with every cell under a secret's header masked.
pub(super) fn mask_columns(text: &str) -> String {
    if !text.contains(CELL) {
        return text.to_owned();
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len());
    let mut secret_columns: Vec<usize> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if !is_row(line) {
            secret_columns.clear();
        } else if !secret_columns.is_empty() && !is_delimiter(line) {
            out.push_str(&mask_cells(line, &secret_columns));
            continue;
        } else if lines.get(at + 1).is_some_and(|next| is_delimiter(next)) {
            secret_columns = cells(line)
                .enumerate()
                .filter(|(_, (start, end))| names_secret(line[*start..*end].trim()))
                .map(|(column, _)| column)
                .collect();
        }
        out.push_str(line);
    }
    out
}

/// Whether the row the text at `pos` stands in is a header: a delimiter
/// row follows it, both within `MAX_ROW`.
pub(super) fn delimiter_follows(bytes: &[u8], pos: usize) -> bool {
    let window = &bytes[pos..bytes.len().min(pos + MAX_ROW)];
    let Some(newline) = window.iter().position(|&b| b == b'\n') else {
        return false;
    };
    let next = &window[newline + 1..];
    let end = next.iter().position(|&b| b == b'\n').unwrap_or(next.len());
    std::str::from_utf8(&next[..end]).is_ok_and(is_delimiter)
}

fn is_row(line: &str) -> bool {
    line.trim_start().starts_with(CELL)
}

/// `|---|:---:|`: dashes, colons, bars and blanks, a dash at least.
fn is_delimiter(line: &str) -> bool {
    let line = line.trim();
    line.contains('-')
        && line
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// Where each cell of a row holds its text: between one bar and the next.
fn cells(line: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let bars: Vec<usize> = line.match_indices(CELL).map(|(at, _)| at).collect();
    (1..bars.len()).map(move |n| (bars[n - 1] + 1, bars[n]))
}

/// The row with its cells in `columns` masked, but those that are empty,
/// masked already or never a secret.
fn mask_cells(line: &str, columns: &[usize]) -> String {
    let mut out = String::with_capacity(line.len());
    let mut written = 0;
    for (column, (start, end)) in cells(line).enumerate() {
        let start = skip_blanks(line.as_bytes(), start);
        let value = line[start..end].trim_end();
        let readable = value.is_empty()
            || holds_mask(value)
            || is_kept(value)
            || names_a_source(line, start, value);
        if columns.contains(&column) && !readable {
            out.push_str(&line[written..start]);
            out.push_str(MASKED);
            written = start + value.len();
        }
    }
    out.push_str(&line[written..]);
    out
}
