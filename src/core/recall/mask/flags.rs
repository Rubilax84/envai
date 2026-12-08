//! A secret passed on a command line: the value of a long flag whose name
//! says secret (`--token x`, `--token=x`, `--password "x"`), and the
//! password switch `-p` of the programs that take one there: after `docker
//! login` or `podman login` as the next word (`-p x`), and for MySQL's
//! clients written against it (`mysql -px`; `-p x` there asks for it and
//! names a database). Elsewhere `-p` is a port or a parent folder
//! (`docker run -p 8080:80`, `mkdir -p dir`) and stays.

use super::key_value::{is_unquoted_value_char, names_secret};
use super::quote::{Quote, mask_quoted};
use super::{Found, MASKED, masked_at, scan_name, scan_while, skip_blanks};

const LONG_FLAG: &str = "--";
const PASSWORD_SWITCH: &str = "-p";

/// How far back the program of a `-p` is looked for. A command whose start
/// is further away keeps its `-p`: the bound keeps the scan linear.
const COMMAND_LOOKBACK: usize = 256;

/// Programs whose `login` subcommand takes `-p <password>`.
const LOGIN_PROGRAMS: &[&str] = &["docker", "podman"];
const LOGIN: &str = "login";

/// Programs that take `-p<password>`, attached.
const ATTACHED_PROGRAMS: &[&str] = &["mysql", "mysqladmin", "mysqldump", "mariadb"];

/// Wrappers skipped before the program's name.
const WRAPPERS: &[&str] = &["sudo"];

/// `--<secret name> <value>` or `--<secret name>=<value>`.
pub(super) fn try_long_flag(text: &str, i: usize, prev: Option<char>) -> Found {
    if !starts_argument(prev) || !text[i..].starts_with(LONG_FLAG) {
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

/// `-p <password>` after `docker login`, `-p<password>` after `mysql`.
pub(super) fn try_password_switch(text: &str, i: usize, prev: Option<char>) -> Found {
    if !starts_argument(prev) || !text[i..].starts_with(PASSWORD_SWITCH) {
        return None;
    }
    let after = i + PASSWORD_SWITCH.len();
    let bytes = text.as_bytes();
    let attached = bytes.get(after).is_some_and(|b| !b.is_ascii_whitespace());
    let value_start = if attached {
        after
    } else {
        skip_blanks(bytes, after)
    };
    // The command is looked for only when an argument follows: most `-p`s
    // have none worth reading back for.
    if bytes
        .get(value_start)
        .is_none_or(|&b| b == b'-' || b.is_ascii_whitespace())
    {
        return None;
    }
    let words = command_words(text, i)?;
    let mut words = words.skip_while(|word| WRAPPERS.contains(word));
    let program = words.next()?.rsplit('/').next()?;
    let takes_it = match attached {
        true => ATTACHED_PROGRAMS.contains(&program),
        false => LOGIN_PROGRAMS.contains(&program) && words.next() == Some(LOGIN),
    };
    if !takes_it {
        return None;
    }
    mask_argument(text, i, value_start)
}

/// The argument at `value_start` masked, quoted or not, after the text from
/// `i`; none when it is missing, empty, already masked or another flag.
fn mask_argument(text: &str, i: usize, value_start: usize) -> Found {
    let prefix = &text[i..value_start];
    if Quote::at(text.as_bytes(), value_start).is_some() {
        return mask_quoted(text, value_start, prefix);
    }
    let value_end = scan_while(text, value_start, is_unquoted_value_char);
    let value = &text[value_start..value_end];
    if value.is_empty() || masked_at(text, value_start) || value.starts_with('-') {
        return None;
    }
    Some((format!("{prefix}{MASKED}"), value_end))
}

/// An argument starts the text or follows a blank or a quote.
fn starts_argument(prev: Option<char>) -> bool {
    prev.is_none_or(|c| c.is_ascii_whitespace() || matches!(c, '"' | '\''))
}

/// The words of the command a `-p` at `i` belongs to, from its start: past
/// the last line end, `;`, `|`, `&`, `(`, backquote or quote within
/// `COMMAND_LOOKBACK` bytes, or the text's start within them.
fn command_words(text: &str, i: usize) -> Option<impl Iterator<Item = &str>> {
    let from = i.saturating_sub(COMMAND_LOOKBACK);
    let window = &text.as_bytes()[from..i];
    let start = match window.iter().rposition(|&b| is_command_start(b)) {
        Some(at) => from + at + 1,
        None if from == 0 => 0,
        None => return None,
    };
    Some(text.get(start..i)?.split_ascii_whitespace())
}

fn is_command_start(b: u8) -> bool {
    matches!(
        b,
        b'\n' | b'\r' | b';' | b'|' | b'&' | b'(' | b'`' | b'"' | b'\''
    )
}
