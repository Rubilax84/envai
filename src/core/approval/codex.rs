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
    let line = format!("{KEY} = \"{APPROVE}\"\n");
    let mut changed: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    match key_in(&lines, &section) {
        Some(at) => changed[at] = line,
        None => {
            // After the table's last line of its own, before blank lines
            // and the next table.
            let last = (section.first..section.end)
                .rev()
                .find(|&at| !lines[at].trim().is_empty())
                .map_or(section.first, |at| at + 1);
            if last > 0 && !changed[last - 1].ends_with('\n') {
                changed[last - 1].push('\n');
            }
            changed.insert(last, line);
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
