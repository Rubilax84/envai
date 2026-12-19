//! How each agent is started to take part in a room on its own: one turn
//! without its interface, with the room's tools, and allowed to read but not
//! to change anything.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;

use super::mcp::{SERVER, TOOLS};
use crate::core::agent::AgentKind;

/// The room's server as one run of an agent is given it.
pub struct Server {
    /// What the agent lists it under.
    pub name: String,
    /// The program and its arguments.
    pub command: Vec<String>,
}

impl Server {
    /// A server under a name no file can have listed before this run: an
    /// agent that adds a run's settings to those of its files would otherwise
    /// start it with what they set for that name.
    pub fn for_one_run(command: Vec<String>) -> Self {
        let run = RandomState::new().hash_one(std::process::id());
        Self {
            name: format!("{SERVER}-{run:016x}"),
            command,
        }
    }
}

/// Starts an agent for a room.
pub trait RoomGuest: Sync {
    /// Whether the agent can be given the room's server for one run. One that
    /// cannot (Antigravity reads its servers from one file for every folder)
    /// has it added to that file, with `agy mcp add`.
    fn brings_server(&self) -> bool;
    /// What follows the agent's command: `prompt` as its one turn, and
    /// `server` where it brings it.
    fn args(&self, prompt: &str, server: &Server) -> Vec<String>;
}

pub fn of(kind: AgentKind) -> &'static dyn RoomGuest {
    match kind {
        AgentKind::Claude => &ClaudeGuest,
        AgentKind::Codex => &CodexGuest,
        AgentKind::Antigravity => &AntigravityGuest,
    }
}

/// What every agent is asked.
pub fn prompt(room: &str, name: &str) -> String {
    format!(
        "You are {name}, a member of the discussion room \"{room}\". Use the {SERVER} tools: \
         call room_join with room \"{room}\" and name \"{name}\", then do exactly what each \
         answer says next (room_wait for your turn, room_post on it) until an answer says you \
         are done. Do not stop before that. Write nothing outside the tool calls. Do not change \
         any file."
    )
}

struct ClaudeGuest;
struct CodexGuest;
struct AntigravityGuest;

/// The room's tools, as Claude names those of an MCP server.
fn claude_tools(server: &str) -> String {
    let room = TOOLS.map(|tool| format!("mcp__{server}__{tool}"));
    format!("{},{CLAUDE_READS}", room.join(","))
}

/// The only tools of its own Claude has in a room.
const CLAUDE_READS: &str = "Read,Grep,Glob";

/// What Claude may never do in a room, whatever its settings allow.
const CLAUDE_DENIED: &str = "Bash,Edit,Write,NotebookEdit,WebFetch,WebSearch";

impl RoomGuest for ClaudeGuest {
    fn brings_server(&self) -> bool {
        true
    }

    fn args(&self, prompt: &str, server: &Server) -> Vec<String> {
        let config = serde_json::json!({
            "mcpServers": { &server.name: { "command": server.command[0], "args": &server.command[1..] } }
        });
        vec![
            "-p".into(),
            prompt.into(),
            "--mcp-config".into(),
            config.to_string(),
            // No other server, a project's `.mcp.json` included, can stand
            // in for the room under its name.
            "--strict-mcp-config".into(),
            "--permission-mode".into(),
            "default".into(),
            "--tools".into(),
            CLAUDE_READS.into(),
            "--allowedTools".into(),
            claude_tools(&server.name),
            "--disallowedTools".into(),
            CLAUDE_DENIED.into(),
        ]
    }
}

/// How long Codex lets one call of the room's tools run: a wait takes up to
/// 50 seconds.
const CODEX_TOOL_SECONDS: u32 = 120;

impl RoomGuest for CodexGuest {
    fn brings_server(&self) -> bool {
        true
    }

    fn args(&self, prompt: &str, server: &Server) -> Vec<String> {
        // Values in TOML: a JSON string or array of strings reads the same.
        let command = serde_json::to_string(&server.command[0]).unwrap_or_default();
        let args = serde_json::to_string(&server.command[1..]).unwrap_or_default();
        let key = format!("mcp_servers.{}", server.name);
        vec![
            "exec".into(),
            "--skip-git-repo-check".into(),
            "--sandbox".into(),
            "read-only".into(),
            // exec turns down every approval it is asked for, the room's
            // tools included; the sandbox still keeps Codex from writing.
            "-c".into(),
            r#"approval_policy="never""#.into(),
            "-c".into(),
            format!("{key}.command={command}"),
            "-c".into(),
            format!("{key}.args={args}"),
            "-c".into(),
            format!("{key}.tool_timeout_sec={CODEX_TOOL_SECONDS}"),
            "-c".into(),
            format!(r#"{key}.default_tools_approval_mode="approve""#),
            prompt.into(),
        ]
    }
}

/// What Antigravity may never do in a room.
const ANTIGRAVITY_DENIED: [&str; 4] = [
    "command(*)",
    "write_file(*)",
    "read_url(*)",
    "execute_url(*)",
];

impl RoomGuest for AntigravityGuest {
    fn brings_server(&self) -> bool {
        false
    }

    fn args(&self, prompt: &str, _server: &Server) -> Vec<String> {
        // For this run only: the room's tools allowed by name (it has no rule
        // for a whole server), and nothing that runs, writes or goes online.
        let allowed: Vec<String> = TOOLS.map(|tool| format!("mcp({SERVER}/{tool})")).into();
        let settings = serde_json::json!({
            "permissions": { "allow": allowed, "deny": ANTIGRAVITY_DENIED }
        });
        vec![
            "-p".into(),
            prompt.into(),
            "--settings".into(),
            settings.to_string(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> Server {
        Server {
            name: "envai-room-1".into(),
            command: vec!["/bin/envai".into(), "room".into(), "serve".into()],
        }
    }

    #[test]
    fn each_run_names_its_server_anew() {
        let one = Server::for_one_run(Vec::new()).name;
        assert!(one.starts_with("envai-room-"), "{one}");
        assert_ne!(one, Server::for_one_run(Vec::new()).name);
    }

    #[test]
    fn claude_gets_the_server_and_only_reading_tools() {
        let args = of(AgentKind::Claude).args("hi", &server());
        assert_eq!(&args[..2], ["-p", "hi"]);
        let config: serde_json::Value = serde_json::from_str(&args[3]).unwrap();
        assert_eq!(
            config["mcpServers"]["envai-room-1"]["command"],
            "/bin/envai"
        );
        assert_eq!(
            config["mcpServers"]["envai-room-1"]["args"],
            serde_json::json!(["room", "serve"])
        );
        let allowed = &args[args.iter().position(|a| a == "--allowedTools").unwrap() + 1];
        assert!(allowed.contains("mcp__envai-room-1__room_post"));
        assert!(!allowed.contains("Bash"));
        assert!(args.contains(&"--strict-mcp-config".to_owned()));
        assert!(args.windows(2).any(|w| w == ["--tools", "Read,Grep,Glob"]));
        let denied = &args[args.iter().position(|a| a == "--disallowedTools").unwrap() + 1];
        assert!(denied.contains("Bash") && denied.contains("Edit") && denied.contains("Write"));
    }

    #[test]
    fn codex_gets_the_server_in_a_read_only_sandbox() {
        let args = of(AgentKind::Codex).args("hi", &server());
        assert_eq!(args[0], "exec");
        assert!(args.windows(2).any(|w| w == ["--sandbox", "read-only"]));
        assert!(
            args.windows(2)
                .any(|w| w == ["-c", r#"approval_policy="never""#])
        );
        assert!(args.contains(&r#"mcp_servers.envai-room-1.command="/bin/envai""#.to_owned()));
        assert!(args.contains(&r#"mcp_servers.envai-room-1.args=["room","serve"]"#.to_owned()));
        let approve = r#"mcp_servers.envai-room-1.default_tools_approval_mode="approve""#;
        assert!(args.contains(&approve.to_owned()));
        assert_eq!(args.last().unwrap(), "hi");
    }

    #[test]
    fn antigravity_brings_no_server_of_its_own() {
        let guest = of(AgentKind::Antigravity);
        assert!(!guest.brings_server());
        let args = guest.args("hi", &server());
        assert_eq!(&args[..3], ["-p", "hi", "--settings"]);
        let settings: serde_json::Value = serde_json::from_str(&args[3]).unwrap();
        let allowed = &settings["permissions"]["allow"];
        assert_eq!(allowed[2], "mcp(envai-room/room_post)");
        let denied = settings["permissions"]["deny"].to_string();
        assert!(denied.contains("command(*)") && denied.contains("write_file(*)"));
        assert!(of(AgentKind::Claude).brings_server() && of(AgentKind::Codex).brings_server());
    }

    #[test]
    fn the_prompt_names_the_room_and_member() {
        let said = prompt("plan", "Кодекс");
        assert!(said.contains("room_join with room \"plan\" and name \"Кодекс\""));
    }
}
