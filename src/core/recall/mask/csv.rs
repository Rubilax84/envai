//! A CSV whose header names a secret: `user,password`, then the rows below
//! with the cell under that header masked (`bob,[masked]`) unless it only
//! says where the secret comes from (`source`), until a line holds another
//! number of cells. The cells are split by a comma, a semicolon or a tab,
//! whichever makes the header one. A header's cells are names alone
//! (`user`, `"password"`), so code (`f(user, password)`) and prose are
//! none. A cell holding its separator is not told from two.

use super::names::{is_bare_name, names_secret};
use super::table::mask_cells;

/// What may split a row into cells, tried in this order.
const SEPARATORS: &[char] = &[',', ';', '\t'];
/// What may stand around a header's name: blanks and quotes.
const AROUND: &[char] = &[' ', '\t', '"', '\''];

/// `text` with every cell under a secret's header masked.
pub(super) fn mask_columns(text: &str) -> String {
    if !text.contains(SEPARATORS) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut header: Option<Header> = None;
    for line in text.split_inclusive('\n') {
        if let Some(header) = &header {
            let spans: Vec<(usize, usize)> = cells(line, header.separator).collect();
            if spans.len() == header.count {
                out.push_str(&mask_cells(line, spans.into_iter(), &header.columns));
                continue;
            }
        }
        header = Header::of(line);
        out.push_str(line);
    }
    out
}

/// A header's separator, its number of cells and its columns that name a
/// secret.
struct Header {
    separator: char,
    count: usize,
    columns: Vec<usize>,
}

impl Header {
    /// The header `line` is, split by the first of `SEPARATORS` that makes
    /// it one.
    fn of(line: &str) -> Option<Self> {
        SEPARATORS.iter().find_map(|&separator| {
            let spans: Vec<(usize, usize)> = cells(line, separator).collect();
            secret_columns(line, &spans).map(|columns| Self {
                separator,
                count: spans.len(),
                columns,
            })
        })
    }
}

/// Where each cell of a line holds its text, between separators, the
/// line's end left out.
fn cells(line: &str, separator: char) -> impl Iterator<Item = (usize, usize)> + '_ {
    let body = line.trim_end_matches(['\n', '\r']);
    let mut start = 0;
    body.split(separator).map(move |cell| {
        let span = (start, start + cell.len());
        start += cell.len() + separator.len_utf8();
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
    let all_names = names.iter().all(|name| is_bare_name(name));
    if names.len() < 2 || !all_names {
        return None;
    }
    let columns: Vec<usize> = (0..names.len())
        .filter(|&column| names_secret(names[column]))
        .collect();
    (!columns.is_empty()).then_some(columns)
}
