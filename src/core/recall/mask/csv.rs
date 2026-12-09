//! A CSV whose header names a secret: `user,password`, then the rows below
//! with the cell under that header masked (`bob,[masked]`) unless it only
//! says where the secret comes from (`source`), until a line holds another
//! number of cells. A header's cells are names alone (`user`,
//! `"password"`), so code (`f(user, password)`) and prose are none. A cell
//! holding a comma is not told from two.

use super::is_token_char;
use super::names::names_secret;
use super::table::mask_cells;

const CELL: char = ',';
/// What may stand around a header's name: blanks and quotes.
const AROUND: &[char] = &[' ', '\t', '"', '\''];

/// `text` with every cell under a secret's header masked.
pub(super) fn mask_columns(text: &str) -> String {
    if !text.contains(CELL) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    // The header's number of cells, and its columns that name a secret.
    let mut header: Option<(usize, Vec<usize>)> = None;
    for line in text.split_inclusive('\n') {
        let spans: Vec<(usize, usize)> = cells(line).collect();
        match &header {
            Some((count, columns)) if *count == spans.len() => {
                out.push_str(&mask_cells(line, spans.into_iter(), columns));
            }
            _ => {
                header = secret_columns(line, &spans).map(|columns| (spans.len(), columns));
                out.push_str(line);
            }
        }
    }
    out
}

/// Where each cell of a line holds its text, between commas, the line's
/// end left out.
fn cells(line: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let body = line.trim_end_matches(['\n', '\r']);
    let mut start = 0;
    body.split(CELL).map(move |cell| {
        let span = (start, start + cell.len());
        start += cell.len() + CELL.len_utf8();
        span
    })
}

/// The columns of a header that name a secret; none when the line is no
/// header: fewer than two cells, or one that is not a name alone.
fn secret_columns(line: &str, spans: &[(usize, usize)]) -> Option<Vec<usize>> {
    let names: Vec<&str> = spans
        .iter()
        .map(|&(start, end)| line[start..end].trim_matches(AROUND))
        .collect();
    let all_names = names
        .iter()
        .all(|name| !name.is_empty() && name.bytes().all(is_token_char));
    if names.len() < 2 || !all_names {
        return None;
    }
    let columns: Vec<usize> = (0..names.len())
        .filter(|&column| names_secret(names[column]))
        .collect();
    (!columns.is_empty()).then_some(columns)
}
