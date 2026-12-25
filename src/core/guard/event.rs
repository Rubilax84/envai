//! What an agent tells a hook of a call it is about to make.

use std::path::PathBuf;

use serde_json::Value;

use super::act::{Act, said};
use crate::core::agent::AgentKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub agent: AgentKind,
    pub act: Act,
    pub folder: Option<PathBuf>,
    pub session: String,
}

impl Call {
    /// None for a call that does nothing `Act` knows.
    pub fn read(agent: AgentKind, event: &Value) -> Option<Self> {
        let (tool, input, session) = match agent {
            AgentKind::Claude | AgentKind::Codex => {
                (&event["tool_name"], &event["tool_input"], "session_id")
            }
            AgentKind::Antigravity => {
                let call = &event["toolCall"];
                (&call["name"], &call["args"], "conversationId")
            }
        };
        let act = Act::of(agent, tool.as_str()?, input)?;
        let own = folder_given(&act, input);
        let folder = own.or_else(|| said(&event["cwd"]));
        Some(Self {
            agent,
            act,
            folder: folder.map(PathBuf::from),
            session: event[session].as_str().unwrap_or_default().to_owned(),
        })
    }
}

/// The folder a call names for itself. What an MCP server's tool is given
/// under such a name may be anything, a letter's text too.
pub(super) fn folder_given(act: &Act, input: &Value) -> Option<String> {
    match act {
        Act::Calls(_) => None,
        Act::Runs(_) | Act::Writes(_) => [&input["Cwd"], &input["workdir"]]
            .into_iter()
            .find_map(said),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn runs(command: &str) -> Act {
        Act::Runs(command.to_owned())
    }

    #[test]
    fn claude_and_codex_tell_of_a_call_alike() {
        let event = json!({
            "session_id": "s1", "cwd": "/work",
            "tool_name": "Bash", "tool_input": {"command": "ls"},
        });
        for agent in [AgentKind::Claude, AgentKind::Codex] {
            let call = Call::read(agent, &event).unwrap();
            assert_eq!((call.agent, &call.act), (agent, &runs("ls")));
            assert_eq!(call.folder.as_deref(), Some("/work".as_ref()));
            assert_eq!(call.session, "s1");
        }
        assert_eq!(Call::read(AgentKind::Antigravity, &event), None);
    }

    #[test]
    fn antigravity_tells_of_it_its_own_way() {
        let event = json!({
            "conversationId": "c1", "cwd": "/work",
            "toolCall": {"name": "run_command", "args": {"CommandLine": "\"ls\"", "Cwd": "\"/other\""}},
        });
        let call = Call::read(AgentKind::Antigravity, &event).unwrap();
        assert_eq!((&call.act, call.session.as_str()), (&runs("ls"), "c1"));
        assert_eq!(call.folder.as_deref(), Some("/other".as_ref()));
    }

    #[test]
    fn an_mcp_tool_stands_where_the_session_does() {
        let input = json!({"Cwd": "a letter", "workdir": "a letter"});
        let event = |tool: &str, input| json!({"session_id": "s1", "cwd": "/work", "tool_name": tool, "tool_input": input});
        let call = Call::read(AgentKind::Claude, &event("mcp__m__send_message", input)).unwrap();
        assert_eq!(call.folder.as_deref(), Some("/work".as_ref()));
        // A command's own folder is where it runs.
        let input = json!({"command": "ls", "workdir": "/other"});
        let call = Call::read(AgentKind::Codex, &event("Bash", input)).unwrap();
        assert_eq!(call.folder.as_deref(), Some("/other".as_ref()));
    }

    #[test]
    fn what_is_not_told_is_left_out() {
        let event = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}});
        let call = Call::read(AgentKind::Claude, &event).unwrap();
        assert_eq!((call.folder, call.session.as_str()), (None, ""));
        for event in [
            json!({}),
            json!([]),
            json!({"tool_name": "Read", "tool_input": {}}),
        ] {
            assert_eq!(Call::read(AgentKind::Claude, &event), None);
        }
    }
}
