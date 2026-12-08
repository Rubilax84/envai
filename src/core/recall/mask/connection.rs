//! The password of an ADO.NET or ODBC connection string, which names it
//! `Pwd` (`Server=db;User Id=sa;Pwd=x;`): written that way, it is masked
//! wherever it stands. Any other case (`PWD=x`, `pwd=x`) only inside a
//! `;`-separated string that names a server before it (`Server=` or `Data
//! Source=` earlier on the line, within `CONTEXT` bytes): alone it is the
//! shell's working folder (`PWD=/home/x`). `Password=` needs nothing of
//! this: its name says secret (`key_value`).

use super::key_value::is_unquoted_value_char;
use super::{Found, MASKED, is_word_boundary, masked_at, scan_while};

/// The key, matched in any case, and `=`.
const PWD: &str = "pwd=";

/// How a connection string writes the key.
const CONNECTION_SPELLING: &str = "Pwd";

/// What names a server in a connection string.
const SERVER_KEYS: &[&[u8]] = &[b"server=", b"data source="];

/// How far back a server's key is looked for: the bound keeps the scan
/// linear.
const CONTEXT: usize = 128;

pub(super) fn try_pwd(text: &str, i: usize, before: &str) -> Found {
    if !is_word_boundary(before) {
        return None;
    }
    let key = text.get(i..i + PWD.len())?;
    if !key.eq_ignore_ascii_case(PWD) {
        return None;
    }
    let start = i + PWD.len();
    let end = scan_while(text, start, is_unquoted_value_char);
    let spelled = key.starts_with(CONNECTION_SPELLING);
    if end == start || masked_at(text, start) {
        return None;
    }
    if !spelled && !in_connection_string(before.as_bytes()) {
        return None;
    }
    Some((format!("{key}{MASKED}"), end))
}

/// Whether the line written before the key holds a `;` and a server's key.
fn in_connection_string(before: &[u8]) -> bool {
    let window = &before[before.len().saturating_sub(CONTEXT)..];
    let line = &window[window
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |at| at + 1)..];
    line.contains(&b';')
        && SERVER_KEYS.iter().any(|server| {
            line.windows(server.len())
                .any(|window| window.eq_ignore_ascii_case(server))
        })
}
