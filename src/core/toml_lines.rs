//! One `key = value` line of a TOML file, found, replaced, put in or taken
//! out as text. envai has no TOML editor that keeps what a person wrote
//! (comments, spacing, order), so a caller changes the one line here and
//! reads the result back as TOML to check that nothing else moved.

use anyhow::{Result, bail};
use toml::Table;

/// The lines of one table, or of the root: from just after its header (the
/// start of the file for the root) to just before the next header of any
/// table, a sub-table's too.
pub struct Span {
    /// Where its lines start, as an index into the file's lines.
    first: usize,
    end: usize,
}

/// A file's lines, each with its ending, and the ending the file uses.
pub struct Lines<'a> {
    lines: Vec<&'a str>,
    ending: &'static str,
}

fn is_header(line: &str) -> bool {
    line.trim_start().starts_with('[')
}

/// `text` as TOML; `file` names it where it cannot be read. The error says
/// the line, never quotes it: the line may hold a token.
pub fn parse(text: &str, file: &str) -> Result<Table> {
    match text.parse::<Table>() {
        Ok(table) => Ok(table),
        Err(error) => {
            let line = error
                .span()
                .and_then(|span| text.get(..span.start))
                .map(|before| before.matches('\n').count() + 1);
            let at = line.map_or(String::new(), |line| format!(", line {line}"));
            bail!("{file} is not TOML envai can read{at}: {}", error.message())
        }
    }
}

/// The line ending the file uses where it has one; a file that mixes them
/// gets the one it opens with.
fn ending_of(text: &str) -> &'static str {
    match text.find('\n') {
        Some(at) if text[..at].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// How far the value at the start of `rest` goes: a quoted string whole, any
/// other value up to a blank or a comment.
fn value_len(rest: &str) -> usize {
    let mut chars = rest.char_indices();
    match chars.next() {
        Some((_, quote @ ('"' | '\''))) => {
            let mut escaped = false;
            for (at, c) in chars {
                match (c, escaped) {
                    ('\\', false) if quote == '"' => escaped = true,
                    (c, false) if c == quote => return at + 1,
                    _ => escaped = false,
                }
            }
            rest.trim_end().len()
        }
        _ => rest
            .find(|c: char| c.is_whitespace() || c == '#')
            .unwrap_or(rest.len()),
    }
}

/// `line`, the key's own, with `new` where its value was: the indent, the
/// spacing, a comment after it and the line's ending are the person's.
fn with_value(line: &str, new: &str) -> String {
    let after_key = line.find('=').map_or(line.len(), |at| at + 1);
    let spaces = line[after_key..].len() - line[after_key..].trim_start().len();
    let start = after_key + spaces;
    let end = start + value_len(&line[start..]);
    format!("{}{new}{}", &line[..start], &line[end..])
}

impl<'a> Lines<'a> {
    pub fn of(text: &'a str) -> Self {
        Self {
            lines: text.split_inclusive('\n').collect(),
            ending: ending_of(text),
        }
    }

    /// The lines before the first header: where a file keeps its own keys.
    pub fn root(&self) -> Span {
        let end = self
            .lines
            .iter()
            .position(|line| is_header(line))
            .unwrap_or(self.lines.len());
        Span { first: 0, end }
    }

    /// The table whose header is `[<name>]` for one of `names` (a dotted
    /// name, written out as it may be written bare or quoted).
    pub fn table(&self, names: &[String]) -> Option<Span> {
        let header = self
            .lines
            .iter()
            .position(|line| names_table(line, names))?;
        let end = self.lines[header + 1..]
            .iter()
            .position(|line| is_header(line))
            .map_or(self.lines.len(), |at| header + 1 + at);
        Some(Span {
            first: header + 1,
            end,
        })
    }

    /// Where the key stands in the span, if it does.
    pub fn key_in(&self, span: &Span, key: &str) -> Option<usize> {
        (span.first..span.end).find(|&at| {
            let line = self.lines[at].trim_start();
            line.strip_prefix(key)
                .is_some_and(|rest| rest.trim_start().starts_with('='))
        })
    }

    /// The text with `key = value` in the span: the value of a line the key
    /// already has, else a new line after the span's last line of its own,
    /// before blank lines and the next table.
    pub fn put(&self, span: &Span, key: &str, value: &str) -> String {
        let mut changed: Vec<String> = self.lines.iter().map(|line| (*line).to_owned()).collect();
        match self.key_in(span, key) {
            Some(at) => changed[at] = with_value(self.lines[at], value),
            None => {
                let last = (span.first..span.end)
                    .rev()
                    .find(|&at| !self.lines[at].trim().is_empty())
                    .map_or(span.first, |at| at + 1);
                if last > 0 && !changed[last - 1].ends_with('\n') {
                    changed[last - 1].push_str(self.ending);
                }
                changed.insert(last, format!("{key} = {value}{}", self.ending));
            }
        }
        changed.concat()
    }

    /// The text without the line `at`.
    pub fn without(&self, at: usize) -> String {
        let kept = self.lines.iter().enumerate();
        kept.filter(|(line, _)| *line != at)
            .map(|(_, text)| *text)
            .collect()
    }
}

/// Whether `line` is the header of a table called one of `names`.
fn names_table(line: &str, names: &[String]) -> bool {
    let line = line.split('#').next().unwrap_or_default().trim();
    let Some(inner) = line
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    else {
        return false;
    };
    let inner = inner.trim().replace([' ', '\t'], "");
    names.contains(&inner)
}
