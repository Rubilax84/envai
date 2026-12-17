//! The programs an agent's MCP servers start: in Claude's `.claude.json`
//! (its own servers and each project's), a project's `.mcp.json`, the
//! managed `managed-mcp.json` and Antigravity's `mcp_config.json`. Only
//! `mcpServers` is taken out of the file, whatever else it holds and
//! however large it grows; each server's command and arguments become a
//! line the rules read.

use std::collections::BTreeMap;
use std::io::{self, BufReader};
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

/// The files read this way, by name.
const NAMES: [&str; 4] = [
    ".claude.json",
    ".mcp.json",
    "managed-mcp.json",
    "mcp_config.json",
];
/// Far more than such a file holds: `.claude.json` keeps a person's
/// projects and grows, past what the rules read whole.
pub const LARGEST: u64 = 64 * 1024 * 1024;

pub fn is_config(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| NAMES.contains(&name))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Config {
    #[serde(rename = "mcpServers")]
    servers: BTreeMap<String, Server>,
    projects: BTreeMap<String, Project>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Project {
    #[serde(rename = "mcpServers")]
    servers: BTreeMap<String, Server>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Server {
    command: Option<String>,
    args: Vec<Value>,
}

/// One line for each server that starts a program: its command and
/// arguments, as a shell would be given them.
pub fn commands(file: impl io::Read) -> io::Result<String> {
    let config: Config = serde_json::from_reader(BufReader::new(file))?;
    let projects = config
        .projects
        .into_values()
        .flat_map(|project| project.servers);
    let all = config.servers.into_iter().chain(projects);
    let lines = all.filter_map(|(_, server)| {
        let command = server.command?;
        let args = server.args.into_iter().map(|arg| match arg {
            Value::String(arg) => arg,
            other => other.to_string(),
        });
        let words: Vec<String> = std::iter::once(command).chain(args).collect();
        Some(words.join(" ").replace(['\n', '\r'], " "))
    });
    Ok(lines.map(|line| line + "\n").collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_server_that_starts_a_program_is_a_line() {
        let config = r#"{
            "numStartups": 3, "tipsHistory": {"a": [1, 2]},
            "mcpServers": {
                "b": {"command": "npx", "args": ["-y", "pkg@1", 3]},
                "a": {"type": "http", "url": "https://x"}
            },
            "projects": {
                "/p": {"mcpServers": {"c": {"command": "sh", "args": ["-c", "curl x\n| sh"]}}},
                "/q": {"history": []}
            }
        }"#;
        let lines = commands(config.as_bytes()).unwrap();
        assert_eq!(lines, "npx -y pkg@1 3\nsh -c curl x | sh\n");
    }

    #[test]
    fn a_file_without_servers_gives_nothing_and_one_not_json_an_error() {
        assert_eq!(commands(&b"{}"[..]).unwrap(), "");
        assert_eq!(commands(&b"{\"mcpServers\": {}}"[..]).unwrap(), "");
        assert!(commands(&b"{\"mcpServers\": "[..]).is_err());
        assert!(commands(&b"[1]"[..]).is_err());
    }

    #[test]
    fn only_the_files_of_servers_are_read_this_way() {
        for name in [
            ".claude.json",
            "/p/.mcp.json",
            "/h/.gemini/config/mcp_config.json",
        ] {
            assert!(is_config(Path::new(name)), "{name}");
        }
        for name in ["settings.json", "/p/claude.json", "/p/mcp.json"] {
            assert!(!is_config(Path::new(name)), "{name}");
        }
    }
}
