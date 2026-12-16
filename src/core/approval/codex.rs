//! Codex: the key `default_tools_approval_mode = "approve"` in the server's
//! table of `config.toml` approves every tool of the server. envai has no
//! TOML editor that keeps what a person wrote, so the one line is put in or
//! taken out of the table as text, and the result is read back as TOML: a
//! file whose only change is not that line is never written.

use anyhow::{Result, bail};
use toml::{Table, Value};

use crate::core::agent::ToolApproval;
use crate::core::codex::Codex;
use crate::core::toml_lines::{self, Lines};

const FILE: &str = "config.toml";
const SERVERS: &str = "mcp_servers";
const KEY: &str = "default_tools_approval_mode";
const APPROVE: &str = "approve";

/// The headers `[mcp_servers.<server>]` may be written as: the name bare
/// or quoted.
fn headers_of(server: &str) -> [String; 2] {
    [
        format!("{SERVERS}.{server}"),
        format!("{SERVERS}.\"{server}\""),
    ]
}

fn table_of(text: &str) -> Result<Table> {
    toml_lines::parse(text, FILE)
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
    let lines = Lines::of(text);
    let Some(section) = lines.table(&headers_of(server)) else {
        bail!("{FILE} has no table [{SERVERS}.{server}] to put it in")
    };
    let changed = lines.put(&section, KEY, &format!("\"{APPROVE}\""));
    checked(text, changed, server, Some(APPROVE))
}

fn unapprove(text: &str, server: &str) -> Result<String> {
    let lines = Lines::of(text);
    let section = lines.table(&headers_of(server));
    let at = section.and_then(|section| lines.key_in(&section, KEY));
    let Some(at) = at else {
        return Ok(text.to_owned());
    };
    // What a person set to something else is theirs: only the line envai
    // wrote goes.
    if mode_of(&table_of(text)?, server).and_then(Value::as_str) != Some(APPROVE) {
        return Ok(text.to_owned());
    }
    checked(text, lines.without(at), server, None)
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
