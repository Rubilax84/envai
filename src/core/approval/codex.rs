//! Codex: the key `default_tools_approval_mode = "approve"` in the server's
//! table of `config.toml` approves every tool of the server. envai has no
//! TOML editor that keeps what a person wrote, so the one line is put in or
//! taken out of the table as text, and the result is read back as TOML: a
//! file whose only change is not that line is never written.

use anyhow::{Result, bail};
use toml::{Table, Value};

use crate::core::agent::ToolApproval;
use crate::core::codex::Codex;

const FILE: &str = "config.toml";
const SERVERS: &str = "mcp_servers";
const KEY: &str = "default_tools_approval_mode";
const APPROVE: &str = "approve";

/// The lines of the server's own table: from just after its header to just
/// before the next header of any table (a sub-table's too).
struct Section {
    /// Where its lines start, as an index into the file's lines.
    first: usize,
    end: usize,
}

fn is_header(line: &str) -> bool {
    line.trim_start().starts_with('[')
}

/// Whether `line` is the header of the table `[mcp_servers.<server>]`,
/// the name bare or quoted.
fn names_server(line: &str, server: &str) -> bool {
    let line = line.split('#').next().unwrap_or_default().trim();
    let Some(inner) = line
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    else {
        return false;
    };
    let inner = inner.trim();
    [
        format!("{SERVERS}.{server}"),
        format!("{SERVERS}.\"{server}\""),
    ]
    .iter()
    .any(|header| inner.replace([' ', '\t'], "") == *header)
}

fn section_of(lines: &[&str], server: &str) -> Option<Section> {
    let header = lines.iter().position(|line| names_server(line, server))?;
    let end = lines[header + 1..]
        .iter()
        .position(|line| is_header(line))
        .map_or(lines.len(), |at| header + 1 + at);
    Some(Section {
        first: header + 1,
        end,
    })
}

/// Where the key stands in the section, if it does.
fn key_in(lines: &[&str], section: &Section) -> Option<usize> {
    (section.first..section.end).find(|&at| {
        let line = lines[at].trim_start();
        line.strip_prefix(KEY)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    })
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

fn table_of(text: &str) -> Result<Table> {
    match text.parse::<Table>() {
        Ok(table) => Ok(table),
        Err(error) => bail!("{FILE} is not TOML envai can read: {error}"),
    }
}

fn mode_of<'a>(config: &'a Table, server: &str) -> Option<&'a Value> {
    config
        .get(SERVERS)?
        .as_table()?
        .get(server)?
        .as_table()?
        .get(KEY)
}

/// The config as read, with the key out of the server's table: what a
/// change of the one line must leave as it was.
fn without_key(mut config: Table, server: &str) -> Table {
    let table = config
        .get_mut(SERVERS)
        .and_then(Value::as_table_mut)
        .and_then(|servers| servers.get_mut(server))
        .and_then(Value::as_table_mut);
    if let Some(table) = table {
        table.remove(KEY);
    }
    config
}

/// `changed`, once it is checked to differ from `before` in the key alone
/// and to hold `want` there.
fn checked(before: &str, changed: String, server: &str, want: Option<&str>) -> Result<String> {
    let after = table_of(&changed)?;
    let wanted = mode_of(&after, server).and_then(Value::as_str);
    if wanted != want || without_key(table_of(before)?, server) != without_key(after, server) {
        bail!("{FILE} was left as it is: envai could not change just that one line of it")
    }
    Ok(changed)
}

fn approve(text: &str, server: &str) -> Result<String> {
    let before = table_of(text)?;
    if mode_of(&before, server).and_then(Value::as_str) == Some(APPROVE) {
        return Ok(text.to_owned());
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let Some(section) = section_of(&lines, server) else {
        bail!("{FILE} has no table [{SERVERS}.{server}] to put it in")
    };
    let value = format!("\"{APPROVE}\"");
    let ending = ending_of(text);
    let mut changed: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    match key_in(&lines, &section) {
        Some(at) => changed[at] = with_value(lines[at], &value),
        None => {
            // After the table's last line of its own, before blank lines
            // and the next table.
            let last = (section.first..section.end)
                .rev()
                .find(|&at| !lines[at].trim().is_empty())
                .map_or(section.first, |at| at + 1);
            if last > 0 && !changed[last - 1].ends_with('\n') {
                changed[last - 1].push_str(ending);
            }
            changed.insert(last, format!("{KEY} = {value}{ending}"));
        }
    }
    checked(text, changed.concat(), server, Some(APPROVE))
}

fn unapprove(text: &str, server: &str) -> Result<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let at = section_of(&lines, server).and_then(|section| key_in(&lines, &section));
    let Some(at) = at else {
        return Ok(text.to_owned());
    };
    // What a person set to something else is theirs: only the line envai
    // wrote goes.
    if mode_of(&table_of(text)?, server).and_then(Value::as_str) != Some(APPROVE) {
        return Ok(text.to_owned());
    }
    let changed: String = lines
        .iter()
        .enumerate()
        .filter(|(line, _)| *line != at)
        .map(|(_, text)| *text)
        .collect();
    checked(text, changed, server, None)
}

impl ToolApproval for Codex {
    fn approval_file(&self) -> &'static str {
        FILE
    }

    fn approved(&self, text: &str, server: &str, _: &[String]) -> Result<String> {
        approve(text, server)
    }

    fn unapproved(&self, text: &str, server: &str) -> Result<String> {
        unapprove(text, server)
    }

    fn is_approved(&self, text: &str, server: &str, _: &[String]) -> bool {
        let config = text.parse::<Table>();
        let config = config.as_ref().ok();
        config.and_then(|config| mode_of(config, server)) == Some(&Value::from(APPROVE))
    }
}
