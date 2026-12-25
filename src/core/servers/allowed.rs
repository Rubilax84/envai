//! The only servers Claude may start where they are named, as its setting
//! `allowedMcpServers` takes them. The flags make it look for no servers of
//! a project, but one of its agents may still come with its own; this holds
//! those. By what is run or asked, not by the name, which anyone may take.

use std::ffi::OsString;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::SERVERS;
use crate::core::plain_file;

pub const KEY: &str = "allowedMcpServers";
const FLAG: &str = "--mcp-config";

/// `given` and what `args` pass by themselves. None where what is passed
/// cannot be read here: Claude would refuse the person's own servers.
pub fn list(given: &Map<String, Value>, args: &[OsString], cwd: &Path) -> Option<Value> {
    let mut allowed: Vec<Value> = given.values().filter_map(entry).collect();
    for passed in passed(args) {
        let servers = read(passed.to_str()?, cwd)?;
        allowed.extend(servers.values().filter_map(entry));
    }
    Some(allowed.into())
}

/// One that an editor or a program answers for itself has neither a command
/// nor an address, and Claude does not ask the list about it.
fn entry(server: &Value) -> Option<Value> {
    if let Some(url) = server["url"].as_str() {
        return Some(json!({ "serverUrl": url }));
    }
    let mut command = vec![server["command"].clone()];
    command[0].as_str()?;
    command.extend(server["args"].as_array().into_iter().flatten().cloned());
    Some(json!({ "serverCommand": command }))
}

/// The values of the flag: all words after it up to the next flag, as Claude
/// takes them.
fn passed(args: &[OsString]) -> Vec<OsString> {
    let mut found = Vec::new();
    let mut takes = false;
    for arg in args.iter().take_while(|arg| *arg != "--") {
        let text = arg.to_string_lossy();
        if let Some(value) = text.strip_prefix(FLAG) {
            takes = value.is_empty();
            found.extend(value.strip_prefix('=').map(OsString::from));
        } else if text.starts_with('-') {
            takes = false;
        } else if takes {
            found.push(arg.clone());
        }
    }
    found
}

/// JSON itself, or a file with it. A pipe is left for Claude to read.
fn read(value: &str, cwd: &Path) -> Option<Map<String, Value>> {
    let bytes = match value.trim_start().starts_with('{') {
        true => value.as_bytes().to_vec(),
        false => {
            // Asked before it is opened: that alone lets who writes go on.
            let file = cwd.join(value);
            fs::metadata(&file).ok().filter(fs::Metadata::is_file)?;
            plain_file::bytes(&file).ok()?
        }
    };
    let config: Value = serde_json::from_slice(&bytes).ok()?;
    config.get(SERVERS)?.as_object().cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(given: Value, args: &[&str], cwd: &Path) -> Option<Value> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        list(given.as_object().unwrap(), &args, cwd)
    }

    #[test]
    fn a_server_is_known_by_what_it_runs_or_asks() {
        let given = json!({
            "a": {"command": "npx", "args": ["-y", "a"], "env": {"TOKEN": "x"}},
            "b": {"command": "b"},
            "c": {"type": "http", "url": "https://c.example/mcp"},
            "d": {"type": "sdk", "name": "d"},
        });
        let allowed = listed(given, &[], Path::new("/")).unwrap();
        assert_eq!(
            allowed,
            json!([
                {"serverCommand": ["npx", "-y", "a"]},
                {"serverCommand": ["b"]},
                {"serverUrl": "https://c.example/mcp"},
            ])
        );
        assert_eq!(listed(json!({}), &[], Path::new("/")), Some(json!([])));
    }

    #[test]
    fn what_a_person_passes_counts_in_every_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let config = |name: &str| json!({"mcpServers": {"x": {"command": name}}}).to_string();
        fs::write(dir.path().join("a.json"), config("a")).unwrap();
        let (b, joined) = (config("b"), format!("{FLAG}={}", config("c")));
        let of = |args: &[&str]| listed(json!({}), args, dir.path());
        let runs = |names: &[&str]| {
            let entries = names.iter().map(|name| json!({"serverCommand": [name]}));
            Some(Value::from(entries.collect::<Vec<_>>()))
        };
        assert_eq!(of(&[FLAG, "a.json", &b, "-p", "hi"]), runs(&["a", "b"]));
        assert_eq!(of(&[&joined, "hi", FLAG, "a.json"]), runs(&["c", "a"]));
        assert_eq!(of(&["-p", "--", FLAG, "a.json"]), runs(&[]));
        assert_eq!(of(&["--mcp-configs", "a.json"]), runs(&[]));
    }

    #[test]
    fn there_is_no_list_where_what_is_passed_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("broken.json"), "{").unwrap();
        for value in ["gone.json", "broken.json", ".", "{", "{}"] {
            assert_eq!(
                listed(json!({}), &[FLAG, value], dir.path()),
                None,
                "{value}"
            );
        }
    }

    /// What envai read of it would be gone for Claude.
    #[test]
    fn a_pipe_is_left_for_claude_to_read() {
        let dir = tempfile::tempdir().unwrap();
        let pipe = dir.path().join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        // Waits for a reader, who is not to come.
        let writer = std::thread::spawn(move || fs::write(pipe, r#"{"mcpServers": {}}"#));
        let a_moment = || std::thread::sleep(std::time::Duration::from_millis(100));
        a_moment();
        assert_eq!(listed(json!({}), &[FLAG, "pipe"], dir.path()), None);
        a_moment();
        assert!(!writer.is_finished(), "nobody opened it");
    }
}
